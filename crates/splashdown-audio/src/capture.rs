//! Microphone capture via cpal.
//!
//! `cpal::Stream` isn't `Send` on every platform, so a `Recorder` must stay on
//! the thread that created it. The app runs it on a dedicated audio thread.
//!
//! The real-time audio callback mixes incoming frames to mono and writes them
//! into a pre-allocated lock-free SPSC ring buffer (zero locks, zero heap
//! allocations on the audio thread). A lightweight background drainer moves
//! samples from the ring into the recording buffer or, in warm standby mode,
//! into a rolling pre-roll buffer so instant-start dictation never clips the
//! first syllable.

use std::cell::UnsafeCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};
use splashdown_core::AudioClip;

/// SPSC ring capacity in mono samples (power of two: 262,144 samples ≈ 5.4 s at
/// 48 kHz, 1 MiB). The drainer empties it every 25 ms, so normal usage stays
/// near zero occupancy while tolerating brief scheduler stalls.
const RING_CAPACITY: usize = 1 << 18;

/// How often the non-RT drainer empties the SPSC ring into the capture buffer.
const DRAIN_INTERVAL: Duration = Duration::from_millis(25);

/// Rolling pre-roll kept while the microphone is held warm in standby, so
/// pressing the hotkey never clips the first syllable.
pub const PREROLL_MS: u32 = 400;

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("no microphone found")]
    NoDevice,
    #[error("microphone \"{0}\" not found")]
    DeviceNotFound(String),
    #[error("microphone error: {0}")]
    Device(String),
    #[error("unsupported microphone sample format {0:?}")]
    UnsupportedFormat(SampleFormat),
}

/// Names of the available input devices.
pub fn input_devices() -> Result<Vec<String>, CaptureError> {
    let host = cpal::default_host();
    let devices = host
        .input_devices()
        .map_err(|e| CaptureError::Device(e.to_string()))?;
    Ok(devices.filter_map(|d| d.name().ok()).collect())
}

/// Shared, lock-free view of the current input level (RMS of the last
/// callback buffer, 0.0–1.0) for the overlay waveform, and of whether the
/// microphone has gone away.
#[derive(Clone, Default)]
pub struct Level(Arc<LevelInner>);

#[derive(Default)]
struct LevelInner {
    rms: AtomicU32,
    lost: AtomicBool,
    dropped: AtomicUsize,
}

impl Level {
    /// Samples lost to ring overflow since capture began.
    pub fn dropped_samples(&self) -> usize {
        self.0.dropped.load(Ordering::Relaxed)
    }

    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.rms.load(Ordering::Relaxed))
    }
    pub(crate) fn set(&self, v: f32) {
        self.0.rms.store(v.to_bits(), Ordering::Relaxed);
    }
    /// The microphone was unplugged or switched off mid-recording. What it
    /// recorded until then is kept.
    pub fn lost(&self) -> bool {
        self.0.lost.load(Ordering::Relaxed)
    }
}

/// Fixed-size single-producer single-consumer ring buffer for `f32` audio
/// samples. Producer writes without locking or allocating; consumer drains in
/// FIFO order.
struct SpscRing {
    buf: Box<[UnsafeCell<f32>]>,
    mask: usize,
    write: AtomicUsize,
    read: AtomicUsize,
}

// SAFETY: `SpscProducer` is the sole writer (updating slots `[write, read + cap)`
// and publishing via `write.store(Release)`); `SpscConsumer` is the sole reader
// (reading slots `[read, write)` after `write.load(Acquire)` and releasing via
// `read.store(Release)`). Slots never overlap in access, and `f32` is `Copy`.
unsafe impl Sync for SpscRing {}

impl SpscRing {
    fn pair(capacity: usize) -> (SpscProducer, SpscConsumer) {
        assert!(capacity.is_power_of_two() && capacity > 0);
        let buf = (0..capacity)
            .map(|_| UnsafeCell::new(0.0f32))
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let ring = Arc::new(Self {
            buf,
            mask: capacity - 1,
            write: AtomicUsize::new(0),
            read: AtomicUsize::new(0),
        });
        (SpscProducer(ring.clone()), SpscConsumer(ring))
    }
}

struct SpscProducer(Arc<SpscRing>);

impl SpscProducer {
    /// Begins a batch write into the ring on the real-time audio thread.
    fn writer(&self) -> RingWriter<'_> {
        let write = self.0.write.load(Ordering::Relaxed);
        let read = self.0.read.load(Ordering::Acquire);
        let cap = self.0.buf.len();
        RingWriter {
            ring: &self.0,
            write,
            limit: read.wrapping_add(cap),
            dropped: 0,
        }
    }
}

struct RingWriter<'a> {
    ring: &'a SpscRing,
    write: usize,
    limit: usize,
    dropped: usize,
}

impl RingWriter<'_> {
    #[inline]
    fn push(&mut self, sample: f32) {
        if self.write == self.limit {
            self.dropped += 1;
            // Ring is full: never block or allocate on the real-time thread.
            return;
        }
        let idx = self.write & self.ring.mask;
        // SAFETY: `self.write != self.limit` guarantees this slot is beyond the
        // consumer's `read` index and not yet published to `ring.write`, so the
        // producer has exclusive access to it.
        unsafe {
            *self.ring.buf[idx].get() = sample;
        }
        self.write = self.write.wrapping_add(1);
    }

    #[inline]
    fn commit(self) {
        self.ring.write.store(self.write, Ordering::Release);
    }
}

struct SpscConsumer(Arc<SpscRing>);

impl SpscConsumer {
    /// Drains all currently available samples into `sink`, returning how many
    /// were moved.
    fn drain(&mut self, mut sink: impl FnMut(f32)) -> usize {
        let mut r = self.0.read.load(Ordering::Relaxed);
        let w = self.0.write.load(Ordering::Acquire);
        let count = w.wrapping_sub(r);
        if count == 0 {
            return 0;
        }
        let mask = self.0.mask;
        for _ in 0..count {
            // SAFETY: `r` is strictly behind `w` (observed with `Acquire`), so
            // the producer has finished writing this slot and will not overwrite
            // it until we advance `self.0.read` with `Release` below.
            let sample = unsafe { *self.0.buf[r & mask].get() };
            sink(sample);
            r = r.wrapping_add(1);
        }
        self.0.read.store(r, Ordering::Release);
        count
    }
}

/// Non-RT capture state shared between the periodic drainer thread and
/// `Recorder` methods (`take`, `snapshot`, `since`, `begin_capture`,
/// `end_capture`, `stop`). Never touched by the real-time audio callback.
struct CaptureState {
    consumer: SpscConsumer,
    /// Samples accumulated during an active recording.
    buffer: Vec<f32>,
    /// Rolling pre-roll kept while in warm standby (`capturing == false`).
    preroll: VecDeque<f32>,
    preroll_cap: usize,
    capturing: bool,
    stopped: bool,
}

impl CaptureState {
    fn drain(&mut self) {
        let capturing = self.capturing;
        let buffer = &mut self.buffer;
        let preroll = &mut self.preroll;
        let cap = self.preroll_cap;
        self.consumer.drain(|sample| {
            if capturing {
                buffer.push(sample);
            } else if cap > 0 {
                if preroll.len() == cap {
                    preroll.pop_front();
                }
                preroll.push_back(sample);
            }
        });
    }
}

pub struct Recorder {
    stream: Option<Stream>,
    state: Arc<(Mutex<CaptureState>, Condvar)>,
    drainer: Option<JoinHandle<()>>,
    sample_rate: u32,
    level: Level,
}

impl Recorder {
    /// Opens the named input device (or the system default) and starts
    /// recording immediately.
    pub fn start(device_name: Option<&str>) -> Result<Self, CaptureError> {
        Self::open(device_name, true)
    }

    /// Opens the named input device (or the system default) in warm standby:
    /// the stream runs immediately and keeps a rolling [`PREROLL_MS`] pre-roll
    /// until [`Recorder::begin_capture`] is called.
    pub fn start_warm(device_name: Option<&str>) -> Result<Self, CaptureError> {
        Self::open(device_name, false)
    }

    fn open(device_name: Option<&str>, capturing: bool) -> Result<Self, CaptureError> {
        let host = cpal::default_host();
        let device = match device_name {
            None => host.default_input_device().ok_or(CaptureError::NoDevice)?,
            Some(name) => host
                .input_devices()
                .map_err(|e| CaptureError::Device(e.to_string()))?
                .find(|d| d.name().is_ok_and(|n| n == name))
                .ok_or_else(|| CaptureError::DeviceNotFound(name.to_string()))?,
        };
        let config = device
            .default_input_config()
            .map_err(|e| CaptureError::Device(e.to_string()))?;
        Self::record(&device, config, capturing)
    }

    /// Records what the default playback device plays (WASAPI loopback):
    /// the other side of a call, for meeting notes.
    #[cfg(windows)]
    pub fn start_system_output() -> Result<Self, CaptureError> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or(CaptureError::NoDevice)?;
        let config = device
            .default_output_config()
            .map_err(|e| CaptureError::Device(e.to_string()))?;
        // An input stream on an output device is a loopback recording.
        Self::record(&device, config, true)
    }

    fn record(
        device: &cpal::Device,
        config: cpal::SupportedStreamConfig,
        capturing: bool,
    ) -> Result<Self, CaptureError> {
        let sample_rate = config.sample_rate().0;
        let channels = usize::from(config.channels().max(1));
        let (producer, consumer) = SpscRing::pair(RING_CAPACITY);
        let preroll_cap = ((sample_rate as u64 * u64::from(PREROLL_MS)) / 1000) as usize;
        let state = Arc::new((
            Mutex::new(CaptureState {
                consumer,
                buffer: Vec::with_capacity(if capturing {
                    sample_rate as usize * 30
                } else {
                    0
                }),
                preroll: VecDeque::with_capacity(preroll_cap),
                preroll_cap,
                capturing,
                stopped: false,
            }),
            Condvar::new(),
        ));
        let level = Level::default();
        let lost = level.clone();
        let on_error = move |e: cpal::StreamError| {
            tracing::warn!("microphone stream error: {e}");
            // CoreAudio and WASAPI surface USB unplugs and sample-rate changes
            // as either `DeviceNotAvailable` or `BackendSpecific`.
            lost.0.lost.store(true, Ordering::Relaxed);
        };

        macro_rules! build {
            ($t:ty) => {{
                let level = level.clone();
                let mut mixer = Mixer::new(channels);
                device.build_input_stream(
                    &config.clone().into(),
                    move |data: &[$t], _| {
                        push_mono(data, &mut mixer, &producer, &level, |s| {
                            <f32 as cpal::FromSample<$t>>::from_sample_(s)
                        })
                    },
                    on_error,
                    None,
                )
            }};
        }

        let stream = match config.sample_format() {
            SampleFormat::F32 => build!(f32),
            SampleFormat::F64 => build!(f64),
            SampleFormat::I16 => build!(i16),
            SampleFormat::U16 => build!(u16),
            SampleFormat::I24 => build!(cpal::I24),
            SampleFormat::I32 => build!(i32),
            other => return Err(CaptureError::UnsupportedFormat(other)),
        }
        .map_err(|e| CaptureError::Device(e.to_string()))?;
        stream
            .play()
            .map_err(|e| CaptureError::Device(e.to_string()))?;

        let drain_state = state.clone();
        let drainer = std::thread::Builder::new()
            .name("splashdown-audio-drain".into())
            .spawn(move || {
                let (lock, cv) = &*drain_state;
                let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                while !guard.stopped {
                    guard.drain();
                    let (g, _) = cv
                        .wait_timeout(guard, DRAIN_INTERVAL)
                        .unwrap_or_else(|e| e.into_inner());
                    guard = g;
                }
                guard.drain();
            })
            .map_err(|e| CaptureError::Device(format!("Couldn't start audio capture: {e}")))?;

        Ok(Self {
            stream: Some(stream),
            state,
            drainer: Some(drainer),
            sample_rate,
            level,
        })
    }

    pub fn level(&self) -> Level {
        self.level.clone()
    }

    /// Switches a warm standby stream into active capture immediately,
    /// prepending up to [`PREROLL_MS`] of buffered audio so the first word
    /// isn't clipped.
    pub fn begin_capture(&self) {
        let mut guard = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        let s = &mut *guard;
        s.drain();
        self.level.0.dropped.store(0, Ordering::Relaxed);
        s.buffer.clear();
        let cap = s.buffer.capacity();
        let target_cap = self.sample_rate as usize * 30;
        if cap < target_cap {
            s.buffer.reserve(target_cap);
        }
        let (a, b) = s.preroll.as_slices();
        s.buffer.extend_from_slice(a);
        s.buffer.extend_from_slice(b);
        s.preroll.clear();
        s.capturing = true;
    }

    /// Ends active capture and returns everything recorded since
    /// [`begin_capture`](Self::begin_capture) or the last [`take`](Self::take),
    /// returning the stream to warm standby instead of closing the device.
    pub fn end_capture(&self) -> AudioClip {
        let mut s = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        s.drain();
        s.capturing = false;
        s.preroll.clear();
        let samples = std::mem::take(&mut s.buffer);
        AudioClip::new(samples, self.sample_rate)
    }

    /// Takes everything recorded so far, leaving the recorder running. Used
    /// to split content from instruction at the instruction-key tap.
    pub fn take(&self) -> AudioClip {
        let mut s = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        s.drain();
        let samples = std::mem::take(&mut s.buffer);
        AudioClip::new(samples, self.sample_rate)
    }

    /// Bound preview work before copying or resampling a long recording.
    pub fn tail(&self, seconds: usize) -> AudioClip {
        let mut s = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        s.drain();
        let max = seconds.saturating_mul(self.sample_rate as usize);
        AudioClip::new(tail_samples(&s.buffer, max).to_vec(), self.sample_rate)
    }

    /// Copies what's been recorded since the last `take`, without removing
    /// it. Used for the live preview while the user is still speaking.
    pub fn snapshot(&self) -> AudioClip {
        let mut s = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        s.drain();
        let samples = s.buffer.clone();
        AudioClip::new(samples, self.sample_rate)
    }

    /// Copies what's been recorded since the last `take`, starting at sample
    /// `from` (cheaper than `snapshot` for long recordings).
    pub fn since(&self, from: usize) -> AudioClip {
        let mut s = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        s.drain();
        let samples = s
            .buffer
            .get(from..)
            .map(<[f32]>::to_vec)
            .unwrap_or_default();
        AudioClip::new(samples, self.sample_rate)
    }

    fn shutdown(&mut self) {
        if let Some(stream) = self.stream.take() {
            let _ = stream.pause();
            drop(stream);
        }
        {
            let mut s = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
            s.stopped = true;
            self.state.1.notify_all();
        }
        if let Some(handle) = self.drainer.take() {
            let _ = handle.join();
        }
    }

    /// Stops recording and returns what was captured since the last `take`.
    pub fn stop(mut self) -> AudioClip {
        self.shutdown();
        let mut s = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        s.drain();
        let samples = std::mem::take(&mut s.buffer);
        AudioClip::new(samples, self.sample_rate)
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// A channel counts as carrying sound while its power is at least this
/// much of the loudest channel's (-20 dB).
const LIVE_CHANNEL: f32 = 0.01;
/// How much of each buffer's power goes into a channel's running power:
/// about a tenth of a second to follow a change.
const POWER_FOLLOWS: f32 = 0.1;

/// What the audio callback keeps from one call to the next: which channels
/// carry sound. Pre-allocated once when the stream starts so callbacks never
/// allocate.
struct Mixer {
    channels: usize,
    /// Each channel's running power, once a buffer has come.
    power: Vec<f32>,
    /// This buffer's power per channel (kept here so the callback doesn't
    /// allocate).
    now: Vec<f32>,
    heard: bool,
}

impl Mixer {
    fn new(channels: usize) -> Self {
        let channels = channels.max(1);
        Self {
            channels,
            power: vec![0.0; channels],
            now: vec![0.0; channels],
            heard: false,
        }
    }

    /// Mixes interleaved frames down to mono into `out`: the average of the
    /// channels that carry sound, not of all of them. An audio interface with
    /// a microphone on one input of eight would otherwise record it at an
    /// eighth of its level. Returns the buffer's loudness (RMS), if it held
    /// any frames.
    fn mix<T: Copy>(
        &mut self,
        data: &[T],
        convert: impl Fn(T) -> f32,
        mut out: impl FnMut(f32),
    ) -> Option<f32> {
        let n = self.channels;
        let frames = data.len() / n;
        if frames == 0 {
            return None;
        }
        let mut sum_sq = 0.0f32;
        if n == 1 {
            for &x in data {
                let s = convert(x);
                out(s);
                sum_sq += s * s;
            }
            return Some((sum_sq / frames as f32).sqrt());
        }
        self.now.fill(0.0);
        for frame in data.chunks_exact(n) {
            for (power, &x) in self.now.iter_mut().zip(frame) {
                let s = convert(x);
                *power += s * s;
            }
        }
        for (power, now) in self.power.iter_mut().zip(&self.now) {
            let now = now / frames as f32;
            *power = if self.heard {
                *power + POWER_FOLLOWS * (now - *power)
            } else {
                now
            };
        }
        self.heard = true;
        let loudest = self.power.iter().copied().fold(0.0f32, f32::max);
        let floor = loudest * LIVE_CHANNEL;
        // All of them in silence, when none stands out.
        let live = self.power.iter().filter(|&&p| p >= floor).count().max(1);
        for frame in data.chunks_exact(n) {
            let sum: f32 = frame
                .iter()
                .zip(&self.power)
                .filter(|&(_, &p)| p >= floor)
                .map(|(&x, _)| convert(x))
                .sum();
            let s = sum / live as f32;
            out(s);
            sum_sq += s * s;
        }
        Some((sum_sq / frames as f32).sqrt())
    }
}

fn tail_samples(samples: &[f32], max: usize) -> &[f32] {
    &samples[samples.len().saturating_sub(max)..]
}

fn push_mono<T: Copy>(
    data: &[T],
    mixer: &mut Mixer,
    producer: &SpscProducer,
    level: &Level,
    convert: impl Fn(T) -> f32,
) {
    let mut writer = producer.writer();
    if let Some(rms) = mixer.mix(data, convert, |s| writer.push(s)) {
        level.set(rms);
    }
    if writer.dropped != 0 {
        level.0.dropped.fetch_add(writer.dropped, Ordering::Relaxed);
    }
    writer.commit();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(frames: usize) -> Vec<f32> {
        (0..frames).map(|i| (i as f32 * 0.3).sin() * 0.5).collect()
    }

    #[test]
    fn ring_preserves_order_across_wraparound_and_concurrent_reads() {
        let (producer, mut consumer) = SpscRing::pair(16);
        let level = Level::default();
        let mut mixer = Mixer::new(1);

        let mut received = Vec::new();
        for batch in 0..20 {
            let samples: Vec<f32> = (0..7).map(|j| (batch * 7 + j) as f32).collect();
            push_mono(&samples, &mut mixer, &producer, &level, |s| s);
            consumer.drain(|s| received.push(s));
        }
        let expected: Vec<f32> = (0..140).map(|i| i as f32).collect();
        assert_eq!(received, expected);
    }

    #[test]
    fn overflow_is_reported_without_dropping_earlier_samples() {
        let (producer, mut consumer) = SpscRing::pair(4);
        let level = Level::default();
        push_mono(&[0.5; 10], &mut Mixer::new(1), &producer, &level, |v| v);
        assert_eq!(level.dropped_samples(), 6);
        assert_eq!(consumer.drain(|s| assert_eq!(s, 0.5)), 4);
    }

    #[test]
    #[ignore = "release benchmark, run with --ignored --nocapture"]
    fn benchmark_preview_window() {
        let rate = 48_000;
        let samples = tone(rate * 120);
        for seconds in [120, 20] {
            let mut times = Vec::new();
            for _ in 0..5 {
                let start = std::time::Instant::now();
                let copy = tail_samples(&samples, rate * seconds).to_vec();
                let output =
                    crate::resample::resample(&copy, rate as u32, crate::TARGET_SAMPLE_RATE);
                std::hint::black_box(&output);
                times.push(start.elapsed());
                assert_eq!(output.len(), seconds * 16_000);
            }
            times.sort();
            println!(
                "{seconds}s preview copy and resample, median {:?}",
                times[2]
            );
        }
    }

    #[test]
    fn preview_window_is_bounded() {
        let samples = [1., 2., 3., 4.];
        assert_eq!(tail_samples(&samples, 2), [3., 4.]);
        assert_eq!(tail_samples(&samples, 10), samples);
        assert!(tail_samples(&samples, 0).is_empty());
    }

    #[test]
    fn ring_drops_excess_without_blocking_when_full() {
        let (producer, mut consumer) = SpscRing::pair(4);
        let mut w = producer.writer();
        for i in 0..10 {
            w.push(i as f32);
        }
        w.commit();
        let mut got = Vec::new();
        consumer.drain(|s| got.push(s));
        assert_eq!(got, [0.0, 1.0, 2.0, 3.0]);
    }

    #[test]
    fn preroll_keeps_only_the_latest_window_and_prepends_on_begin() {
        let (producer, consumer) = SpscRing::pair(64);
        let mut state = CaptureState {
            consumer,
            buffer: Vec::new(),
            preroll: VecDeque::with_capacity(4),
            preroll_cap: 4,
            capturing: false,
            stopped: false,
        };
        let mut w = producer.writer();
        for i in 1..=6 {
            w.push(i as f32);
        }
        w.commit();
        state.drain();
        assert_eq!(
            state.preroll.iter().copied().collect::<Vec<_>>(),
            [3.0, 4.0, 5.0, 6.0]
        );

        // Transition to capture prepends pre-roll and appends new samples.
        let (a, b) = state.preroll.as_slices();
        state.buffer.extend_from_slice(a);
        state.buffer.extend_from_slice(b);
        state.preroll.clear();
        state.capturing = true;

        let mut w = producer.writer();
        w.push(7.0);
        w.push(8.0);
        w.commit();
        state.drain();
        assert_eq!(state.buffer, [3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    }

    #[test]
    fn a_microphone_on_one_input_of_eight_keeps_its_level() {
        let voice = tone(480);
        let mut data = Vec::new();
        for &s in &voice {
            data.push(s);
            data.extend([0.0f32; 7]);
        }
        let mut mixer = Mixer::new(8);
        let mut out = Vec::new();
        let rms = mixer.mix(&data, |s| s, |s| out.push(s)).unwrap();
        assert_eq!(out, voice);
        assert!(rms > 0.3, "{rms}");
    }

    #[test]
    fn channels_that_all_carry_sound_are_averaged() {
        // A stereo microphone: the same voice on both, one a little quieter.
        let voice = tone(480);
        let data: Vec<f32> = voice.iter().flat_map(|&s| [s, s * 0.5]).collect();
        let mut mixer = Mixer::new(2);
        let mut out = Vec::new();
        mixer.mix(&data, |s| s, |s| out.push(s)).unwrap();
        for (mixed, s) in out.iter().zip(&voice) {
            assert!((mixed - s * 0.75).abs() < 1e-6);
        }
        // And silence on every channel is silence, not a division by zero.
        let mut mixer = Mixer::new(2);
        let mut zeros = Vec::new();
        assert_eq!(mixer.mix(&[0.0f32; 8], |s| s, |s| zeros.push(s)), Some(0.0));
        assert_eq!(zeros, [0.0; 4]);
        let mut empty = Vec::new();
        assert_eq!(
            mixer.mix(&[0.0f32; 1], |s| s, |s| empty.push(s)),
            None,
            "not a whole frame"
        );
    }
}
