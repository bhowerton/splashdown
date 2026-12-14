//! Owns the microphone on a dedicated thread (cpal streams can't move
//! between threads) and serves start/take/stop requests.
//!
//! When warm-mic standby is enabled, keeps the chosen input stream open with a
//! rolling pre-roll so pressing the hotkey begins capturing in under a
//! millisecond without clipping the first syllable.

use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use splashdown_audio::{Level, Recorder};
use splashdown_core::AudioClip;

/// How long a finished recording carries on after the key is released.
const RELEASE_TAIL: Duration = Duration::from_millis(200);

enum Command {
    /// Enable or disable warm-mic standby for the preferred devices.
    SetWarm(bool, Vec<String>),
    /// Start recording from the preferred device (or the automatic choice).
    /// The reply names the microphone that was opened.
    Start(Vec<String>, Sender<Result<(Level, Option<String>), String>>),
    /// Return what's been recorded so far and keep recording.
    Take(Sender<AudioClip>),
    /// Copy only the preview window, leaving the full recording in place.
    Snapshot(Sender<AudioClip>),
    Stop(Sender<AudioClip>),
    /// Copy what's been recorded from a sample on, leaving it in place.
    Since(usize, Sender<AudioClip>),
}

pub struct AudioWorker {
    tx: Sender<Command>,
}

struct WarmStream {
    recorder: Recorder,
    /// Preferred device list this warm stream was opened for.
    preferred: Vec<String>,
    /// Resolved human-readable device name.
    name: Option<String>,
}

impl AudioWorker {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<Command>();
        std::thread::Builder::new()
            .name("splashdown-audio".into())
            .spawn(move || {
                let mut recorder: Option<Recorder> = None;
                let mut active_from_warm = false;
                let mut active_preferred: Vec<String> = Vec::new();
                let mut active_name: Option<String> = None;
                let mut warm: Option<WarmStream> = None;
                let mut warm_enabled = false;
                let mut warm_preferred: Vec<String> = Vec::new();

                let open_warm = |preferred: &[String]| -> Option<WarmStream> {
                    let inputs = splashdown_audio::devices::inputs();
                    let device = splashdown_audio::devices::choose(preferred, &inputs);
                    let name = splashdown_audio::devices::resolve(preferred, &inputs);
                    match Recorder::start_warm(device.as_deref()) {
                        Ok(rec) => {
                            tracing::debug!(
                                "warm mic {} ready",
                                device.as_deref().unwrap_or("(system default)")
                            );
                            Some(WarmStream {
                                recorder: rec,
                                preferred: preferred.to_vec(),
                                name,
                            })
                        }
                        Err(e) => {
                            tracing::warn!("couldn't keep warm mic open: {e}");
                            None
                        }
                    }
                };

                loop {
                    // A healthy stream can still be the wrong device after a dock
                    // connects. Refresh only during standby, never on the hotkey.
                    let cmd = if warm.is_some() && recorder.is_none() {
                        match rx.recv_timeout(Duration::from_secs(2)) {
                            Ok(cmd) => cmd,
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                let wanted = splashdown_audio::devices::resolve(
                                    &warm_preferred,
                                    &splashdown_audio::devices::inputs(),
                                );
                                if warm
                                    .as_ref()
                                    .is_some_and(|w| w.recorder.level().lost() || w.name != wanted)
                                {
                                    drop(warm.take());
                                    warm = open_warm(&warm_preferred);
                                }
                                continue;
                            }
                        }
                    } else if let Ok(cmd) = rx.recv() {
                        cmd
                    } else {
                        break;
                    };

                    match cmd {
                        Command::SetWarm(enabled, preferred) => {
                            warm_enabled = enabled;
                            warm_preferred = preferred;
                            if !enabled {
                                drop(warm.take());
                            } else if recorder.is_none() {
                                let matches = warm.as_ref().is_some_and(|w| {
                                    w.preferred == warm_preferred && !w.recorder.level().lost()
                                });
                                if !matches {
                                    drop(warm.take());
                                    warm = open_warm(&warm_preferred);
                                }
                            }
                        }
                        Command::Start(preferred, reply) => {
                            // A new session replaces any unfinished one.
                            drop(recorder.take());
                            active_from_warm = false;

                            // Reuse the warm standby stream if healthy and matching.
                            if let Some(w) = warm.take() {
                                if w.preferred == preferred && !w.recorder.level().lost() {
                                    let started = std::time::Instant::now();
                                    w.recorder.begin_capture();
                                    tracing::debug!(
                                        "warm mic {} started in {} us",
                                        w.name.as_deref().unwrap_or("(system default)"),
                                        started.elapsed().as_micros()
                                    );
                                    let _ = reply.send(Ok((w.recorder.level(), w.name.clone())));
                                    active_from_warm = true;
                                    active_preferred = w.preferred;
                                    active_name = w.name;
                                    recorder = Some(w.recorder);
                                    continue;
                                }
                                drop(w);
                            }

                            let inputs = splashdown_audio::devices::inputs();
                            let device = splashdown_audio::devices::choose(&preferred, &inputs);
                            let name = splashdown_audio::devices::resolve(&preferred, &inputs);
                            let started = std::time::Instant::now();
                            let result =
                                Recorder::start(device.as_deref()).map_err(|e| e.to_string());
                            tracing::debug!(
                                "mic {} opened in {} ms",
                                device.as_deref().unwrap_or("(system default)"),
                                started.elapsed().as_millis()
                            );
                            let _ = reply.send(
                                result
                                    .as_ref()
                                    .map(|r| (r.level(), name.clone()))
                                    .map_err(Clone::clone),
                            );
                            if let Ok(rec) = result {
                                active_from_warm = warm_enabled;
                                active_preferred = preferred;
                                active_name = name;
                                recorder = Some(rec);
                            }
                        }
                        Command::Take(reply) => {
                            let clip = recorder
                                .as_ref()
                                .map(Recorder::take)
                                .unwrap_or_else(empty_clip);
                            let _ = reply.send(clip);
                        }
                        Command::Snapshot(reply) => {
                            let clip = recorder
                                .as_ref()
                                .map(|r| r.tail(crate::preview::MAX_SECONDS))
                                .unwrap_or_else(empty_clip);
                            let _ = reply.send(clip);
                        }
                        Command::Since(from, reply) => {
                            let clip = recorder
                                .as_ref()
                                .map(|r| r.since(from))
                                .unwrap_or_else(empty_clip);
                            let _ = reply.send(clip);
                        }
                        Command::Stop(reply) => {
                            let clip = match recorder.take() {
                                Some(rec)
                                    if warm_enabled
                                        && active_from_warm
                                        && !rec.level().lost()
                                        && active_preferred == warm_preferred =>
                                {
                                    let clip = rec.end_capture();
                                    warm = Some(WarmStream {
                                        recorder: rec,
                                        preferred: active_preferred.clone(),
                                        name: active_name.clone(),
                                    });
                                    clip
                                }
                                Some(rec) => {
                                    let clip = rec.stop();
                                    if warm_enabled {
                                        warm = open_warm(&warm_preferred);
                                    }
                                    clip
                                }
                                None => empty_clip(),
                            };
                            active_from_warm = false;
                            let _ = reply.send(clip);
                        }
                    }
                }
            })
            .expect("spawn audio thread");
        Self { tx }
    }

    pub fn set_warm(&self, enabled: bool, preferred: Vec<String>) {
        let _ = self.tx.send(Command::SetWarm(enabled, preferred));
    }

    pub fn start(&self, preferred: Vec<String>) -> Result<(Level, Option<String>), String> {
        let (tx, rx) = mpsc::channel();
        self.tx
            .send(Command::Start(preferred, tx))
            .map_err(|_| "audio thread stopped".to_string())?;
        rx.recv().map_err(|_| "audio thread stopped".to_string())?
    }

    pub fn take(&self) -> AudioClip {
        self.request(Command::Take)
    }

    pub fn snapshot(&self) -> AudioClip {
        self.request(Command::Snapshot)
    }

    pub fn stop(&self) -> AudioClip {
        self.request(Command::Stop)
    }

    /// Stops a recording the user finished. People let go of the key as
    /// they say the last syllable, so it keeps recording for `RELEASE_TAIL`
    /// first; cancelling uses `stop`, which doesn't wait.
    pub fn finish(&self) -> AudioClip {
        std::thread::sleep(RELEASE_TAIL);
        self.stop()
    }

    /// The recording from sample `from` on (since the last `take`).
    pub fn since(&self, from: usize) -> AudioClip {
        let (tx, rx) = mpsc::channel();
        if self.tx.send(Command::Since(from, tx)).is_err() {
            return empty_clip();
        }
        rx.recv().unwrap_or_else(|_| empty_clip())
    }

    fn request(&self, make: fn(Sender<AudioClip>) -> Command) -> AudioClip {
        let (tx, rx) = mpsc::channel();
        if self.tx.send(make(tx)).is_err() {
            return empty_clip();
        }
        rx.recv().unwrap_or_else(|_| empty_clip())
    }
}

fn empty_clip() -> AudioClip {
    AudioClip::new(Vec::new(), splashdown_audio::TARGET_SAMPLE_RATE)
}
