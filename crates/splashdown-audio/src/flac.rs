//! Compact, lossless 16-bit mono FLAC encoder (RFC 9639) for cloud speech-to-text
//! uploads. Typically cuts 16 kHz speech payload size by 45–60% relative to raw
//! WAV with bit-for-bit identical PCM samples and no external codec dependency.

use splashdown_core::AudioClip;

/// Standard FLAC Subset block size (256 ms at 16 kHz).
const BLOCK_SIZE: usize = 4096;

/// Encodes `clip` as a lossless 16-bit PCM mono FLAC stream.
pub fn encode(clip: &AudioClip) -> Vec<u8> {
    let pcm: Vec<i16> = clip
        .samples
        .iter()
        .map(|&s| (s.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16)
        .collect();
    encode_pcm16(&pcm, clip.sample_rate)
}

/// Encodes 16-bit mono PCM samples at `sample_rate` Hz into a FLAC byte stream.
pub fn encode_pcm16(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(64 + samples.len());
    out.extend_from_slice(b"fLaC");
    write_streaminfo(&mut out, sample_rate, samples.len() as u64);

    if samples.is_empty() {
        return out;
    }

    for (frame_idx, chunk) in samples.chunks(BLOCK_SIZE).enumerate() {
        write_frame(&mut out, chunk, sample_rate, frame_idx as u64);
    }
    out
}

fn write_streaminfo(out: &mut Vec<u8>, sample_rate: u32, total_samples: u64) {
    // Last-metadata-block flag (0x80) | STREAMINFO type (0), length = 34 bytes.
    out.extend_from_slice(&[0x80, 0x00, 0x00, 34]);
    // Fixed-blocksize stream: min == max == BLOCK_SIZE (RFC 9639 allows the
    // final frame to be shorter than BLOCK_SIZE).
    let block_size = BLOCK_SIZE as u16;
    out.extend_from_slice(&block_size.to_be_bytes());
    out.extend_from_slice(&block_size.to_be_bytes());
    // min_framesize (24-bit) = 0 (unknown), max_framesize (24-bit) = 0 (unknown).
    out.extend_from_slice(&[0u8; 6]);

    // 20-bit sample_rate | 3-bit (channels - 1 = 0) | 5-bit (bps - 1 = 15) | 36-bit total_samples
    let sr = u64::from(sample_rate & 0xF_FFFF);
    let bps_minus_1 = 15u64;
    let total = total_samples & 0xF_FFFF_FFFF;
    let packed = (sr << 44) | (bps_minus_1 << 36) | total;
    out.extend_from_slice(&packed.to_be_bytes());

    // 128-bit MD5: all-zero means unset (explicitly allowed by RFC 9639).
    out.extend_from_slice(&[0u8; 16]);
}

fn write_frame(out: &mut Vec<u8>, samples: &[i16], sample_rate: u32, frame_idx: u64) {
    let frame_start = out.len();
    let n = samples.len();

    // Sync code (14 bits = 0x3FFE), reserved (0), fixed blocking strategy (0).
    out.push(0xFF);
    out.push(0xF8);

    // Block size code (4 bits) + sample rate code (4 bits).
    let (bs_code, bs_extra): (u8, Option<u16>) = if n == BLOCK_SIZE {
        (0b1100, None) // 4096
    } else if n <= 256 {
        (0b0110, Some((n - 1) as u16)) // 8-bit (n - 1)
    } else {
        (0b0111, Some((n - 1) as u16)) // 16-bit (n - 1)
    };
    let (sr_code, sr_extra): (u8, Option<u16>) = match sample_rate {
        8_000 => (0b0100, None),
        16_000 => (0b0101, None),
        22_050 => (0b0110, None),
        24_000 => (0b0111, None),
        32_000 => (0b1000, None),
        44_100 => (0b1001, None),
        48_000 => (0b1010, None),
        r if r <= 65_535 => (0b1101, Some(r as u16)), // 16-bit Hz
        r => (0b1110, Some((r / 10).min(65_535) as u16)), // 16-bit tens of Hz
    };
    out.push((bs_code << 4) | sr_code);

    // Channel assignment = mono (0b0000), sample size = 16-bit (0b100), reserved (0).
    out.push(0b0000_1000);

    // UTF-8 coded frame number.
    write_utf8_u64(out, frame_idx);

    if let Some(v) = bs_extra {
        if bs_code == 0b0110 {
            out.push(v as u8);
        } else {
            out.extend_from_slice(&v.to_be_bytes());
        }
    }
    if let Some(v) = sr_extra {
        out.extend_from_slice(&v.to_be_bytes());
    }

    // Header CRC-8 over all frame header bytes written so far.
    let hdr_crc = crc8(&out[frame_start..]);
    out.push(hdr_crc);

    // Encode mono subframe into a bit writer.
    let mut bw = BitWriter::new();
    encode_subframe(&mut bw, samples);
    bw.flush_to(out);

    // Frame footer CRC-16 over the entire frame from sync code through padding.
    let frame_crc = crc16(&out[frame_start..]);
    out.extend_from_slice(&frame_crc.to_be_bytes());
}

fn encode_subframe(bw: &mut BitWriter, samples: &[i16]) {
    let n = samples.len();
    // Constant subframe (e.g. silence): 1 header byte + 2 sample bytes.
    if samples.iter().all(|&s| s == samples[0]) {
        bw.write_bits(0, 8); // pad(0) | type=000000 (CONSTANT) | wasted=0
        bw.write_signed(i64::from(samples[0]), 16);
        return;
    }

    // Try fixed predictors orders 0..=4 and pick the smallest valid encoding.
    struct FixedChoice {
        order: usize,
        partition_order: usize,
        params: Vec<u8>,
        residuals: Vec<i64>,
        bits: usize,
    }
    let verbatim_bits = 8 + n * 16;
    let mut best: Option<FixedChoice> = None;

    for order in 0..=4 {
        if n <= order {
            continue;
        }
        let residuals = fixed_residuals(samples, order);
        let po = best_partition_order(n, order);
        let partitions = 1usize << po;
        let part_size = n >> po;
        let mut params = Vec::with_capacity(partitions);
        // Header (8) + warm-up (order*16) + method(2) + partition_order(4)
        let mut bits = 8 + order * 16 + 6;
        let mut ok = true;
        let mut idx = 0usize;
        for p in 0..partitions {
            let count = if p == 0 { part_size - order } else { part_size };
            let slice = &residuals[idx..idx + count];
            idx += count;
            let Some((param, part_bits)) = best_rice_param(slice) else {
                ok = false;
                break;
            };
            params.push(param);
            bits += 4 + part_bits;
            if bits >= verbatim_bits {
                ok = false;
                break;
            }
        }
        if ok && best.as_ref().is_none_or(|b| bits < b.bits) {
            best = Some(FixedChoice {
                order,
                partition_order: po,
                params,
                residuals,
                bits,
            });
        }
    }

    if let Some(FixedChoice {
        order,
        partition_order: po,
        params,
        residuals,
        ..
    }) = best
    {
        // pad(0) | type = 001000 + order | wasted(0)
        let header = ((8 + order) as u64) << 1;
        bw.write_bits(header, 8);
        for &s in &samples[..order] {
            bw.write_signed(i64::from(s), 16);
        }
        // Residual coding method = 00 (4-bit Rice parameter), 4-bit partition order.
        bw.write_bits(0, 2);
        bw.write_bits(po as u64, 4);
        let part_size = n >> po;
        let mut idx = 0usize;
        for (p, &param) in params.iter().enumerate() {
            let count = if p == 0 { part_size - order } else { part_size };
            bw.write_bits(u64::from(param), 4);
            let mask = (1u64 << param) - 1;
            for &r in &residuals[idx..idx + count] {
                let u = zigzag(r);
                let q = u >> param;
                bw.write_unary(q);
                if param > 0 {
                    bw.write_bits(u & mask, param);
                }
            }
            idx += count;
        }
    } else {
        // Verbatim subframe fallback: pad(0) | type=000001 | wasted=0
        bw.write_bits(0b0000_0010, 8);
        for &s in samples {
            bw.write_signed(i64::from(s), 16);
        }
    }
}

fn fixed_residuals(samples: &[i16], order: usize) -> Vec<i64> {
    let mut res = Vec::with_capacity(samples.len() - order);
    match order {
        0 => {
            for &s in samples {
                res.push(i64::from(s));
            }
        }
        1 => {
            for i in 1..samples.len() {
                res.push(i64::from(samples[i]) - i64::from(samples[i - 1]));
            }
        }
        2 => {
            for i in 2..samples.len() {
                let p = 2 * i64::from(samples[i - 1]) - i64::from(samples[i - 2]);
                res.push(i64::from(samples[i]) - p);
            }
        }
        3 => {
            for i in 3..samples.len() {
                let p = 3 * i64::from(samples[i - 1]) - 3 * i64::from(samples[i - 2])
                    + i64::from(samples[i - 3]);
                res.push(i64::from(samples[i]) - p);
            }
        }
        4 => {
            for i in 4..samples.len() {
                let p = 4 * i64::from(samples[i - 1]) - 6 * i64::from(samples[i - 2])
                    + 4 * i64::from(samples[i - 3])
                    - i64::from(samples[i - 4]);
                res.push(i64::from(samples[i]) - p);
            }
        }
        _ => unreachable!(),
    }
    res
}

fn best_partition_order(n: usize, order: usize) -> usize {
    let mut po = 0;
    for candidate in 1..=4 {
        let parts = 1usize << candidate;
        if n.is_multiple_of(parts) && (n / parts) > order && (n / parts) >= 64 {
            po = candidate;
        }
    }
    po
}

#[inline]
fn zigzag(r: i64) -> u64 {
    if r >= 0 {
        (r as u64) << 1
    } else {
        (((-r) as u64) << 1) - 1
    }
}

/// Finds the 4-bit Rice parameter (`0..=14`) minimizing exact encoded bit
/// length for `residuals`. Returns `None` if residuals would exceed safe unary
/// lengths (causing fallback to a Verbatim subframe).
fn best_rice_param(residuals: &[i64]) -> Option<(u8, usize)> {
    let mut best: Option<(u8, usize)> = None;
    for k in 0u8..=14 {
        let mut bits = 0usize;
        let mut overflow = false;
        for &r in residuals {
            let q = zigzag(r) >> k;
            if q > 4096 {
                overflow = true;
                break;
            }
            bits += (q as usize) + 1 + usize::from(k);
        }
        if !overflow && best.is_none_or(|b| bits < b.1) {
            best = Some((k, bits));
        }
    }
    best
}

fn write_utf8_u64(out: &mut Vec<u8>, v: u64) {
    if v < 0x80 {
        out.push(v as u8);
    } else if v < 0x800 {
        out.push(0xC0 | ((v >> 6) as u8));
        out.push(0x80 | ((v & 0x3F) as u8));
    } else if v < 0x1_0000 {
        out.push(0xE0 | ((v >> 12) as u8));
        out.push(0x80 | (((v >> 6) & 0x3F) as u8));
        out.push(0x80 | ((v & 0x3F) as u8));
    } else if v < 0x20_0000 {
        out.push(0xF0 | ((v >> 18) as u8));
        out.push(0x80 | (((v >> 12) & 0x3F) as u8));
        out.push(0x80 | (((v >> 6) & 0x3F) as u8));
        out.push(0x80 | ((v & 0x3F) as u8));
    } else {
        out.push(0xF8 | ((v >> 24) as u8));
        out.push(0x80 | (((v >> 18) & 0x3F) as u8));
        out.push(0x80 | (((v >> 12) & 0x3F) as u8));
        out.push(0x80 | (((v >> 6) & 0x3F) as u8));
        out.push(0x80 | ((v & 0x3F) as u8));
    }
}

struct BitWriter {
    bytes: Vec<u8>,
    acc: u64,
    bits: u8,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::with_capacity(4096),
            acc: 0,
            bits: 0,
        }
    }

    #[inline]
    fn write_bits(&mut self, value: u64, count: u8) {
        debug_assert!(count <= 32);
        let mask = if count == 64 {
            u64::MAX
        } else {
            (1u64 << count) - 1
        };
        self.acc = (self.acc << count) | (value & mask);
        self.bits += count;
        while self.bits >= 8 {
            self.bits -= 8;
            self.bytes.push((self.acc >> self.bits) as u8);
        }
    }

    #[inline]
    fn write_signed(&mut self, value: i64, count: u8) {
        self.write_bits(value as u64, count);
    }

    #[inline]
    fn write_unary(&mut self, mut zeros: u64) {
        while zeros >= 24 {
            self.write_bits(0, 24);
            zeros -= 24;
        }
        self.write_bits(1, (zeros as u8) + 1);
    }

    fn flush_to(mut self, out: &mut Vec<u8>) {
        if self.bits > 0 {
            self.bytes.push((self.acc << (8 - self.bits)) as u8);
        }
        out.extend_from_slice(&self.bytes);
    }
}

/// FLAC frame header CRC-8 (polynomial x^8 + x^2 + x^1 + 1 = 0x07).
fn crc8(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &b in data {
        crc ^= b;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// FLAC frame footer CRC-16 (polynomial x^16 + x^15 + x^2 + 1 = 0x8005).
fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &b in data {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x8005
            } else {
                crc << 1
            };
        }
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::errors::Error;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    fn decode_flac(bytes: Vec<u8>) -> (Vec<i16>, u32) {
        let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
        let mut hint = Hint::new();
        hint.with_extension("flac");
        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .expect("probe flac");
        let mut format = probed.format;
        let track = format.default_track().expect("track");
        let rate = track.codec_params.sample_rate.expect("sample rate");
        let mut decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())
            .expect("flac decoder");
        let mut out = Vec::new();
        loop {
            let packet = match format.next_packet() {
                Ok(p) => p,
                Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(e) => panic!("next_packet failed: {e}"),
            };
            let decoded = decoder.decode(&packet).expect("decode packet");
            let mut sb = SampleBuffer::<i16>::new(decoded.capacity() as u64, *decoded.spec());
            sb.copy_interleaved_ref(decoded);
            out.extend_from_slice(sb.samples());
        }
        (out, rate)
    }

    #[test]
    fn round_trips_losslessly_across_signals_and_block_boundaries() {
        // 1. Speech-like multi-harmonic signal across multiple blocks + partial tail.
        let speech_like: Vec<i16> = (0..10_005)
            .map(|i| {
                let t = i as f32 / 16_000.0;
                let env = (t * 3.0).sin().abs();
                let v = env
                    * (0.5 * (t * 220.0 * std::f32::consts::TAU).sin()
                        + 0.3 * (t * 660.0 * std::f32::consts::TAU).sin());
                (v * 20_000.0) as i16
            })
            .collect();
        let encoded = encode_pcm16(&speech_like, 16_000);
        let (decoded, rate) = decode_flac(encoded.clone());
        assert_eq!(rate, 16_000);
        assert_eq!(decoded, speech_like);
        let raw_wav_len = 44 + speech_like.len() * 2;
        assert!(
            encoded.len() < raw_wav_len * 6 / 10,
            "expected >40% savings: flac={} wav={}",
            encoded.len(),
            raw_wav_len
        );

        // 2. Silence (constant subframe).
        let silence = vec![0i16; 8_192];
        let enc_sil = encode_pcm16(&silence, 16_000);
        let (dec_sil, _) = decode_flac(enc_sil.clone());
        assert_eq!(dec_sil, silence);
        assert!(
            enc_sil.len() < 200,
            "silence should be tiny: {}",
            enc_sil.len()
        );

        // 3. Full-scale impulses / extreme transitions (verbatim fallback safety).
        let extreme: Vec<i16> = (0..300)
            .map(|i| if i % 2 == 0 { i16::MAX } else { i16::MIN })
            .collect();
        let (dec_ext, _) = decode_flac(encode_pcm16(&extreme, 16_000));
        assert_eq!(dec_ext, extreme);

        // 4. Tiny 1-sample and 48 kHz custom-length clips.
        let tiny = vec![1234i16];
        let (dec_tiny, r) = decode_flac(encode_pcm16(&tiny, 48_000));
        assert_eq!(r, 48_000);
        assert_eq!(dec_tiny, tiny);
    }
}
