//! The DualSense's speaker over Bluetooth: the `Pad` group (route 6) that
//! [`super::haptics`] plays on the pad's USB audio endpoint, sent instead in
//! HID output report `0x39` together with the haptics, when the pad is
//! connected over Bluetooth.
//!
//! Report `0x32` ([`super::bt_haptics`]) has no room for speaker audio, so
//! while the speaker has something to play, the writer sends `0x39` in its
//! place, at the same pace (one every 64/3000 s), and goes back to `0x32`
//! a second after the speaker goes quiet. Report `0x39` (547 bytes, the
//! pad's longest output report; the layout DS5Dongle and KytyPS5 write):
//!
//! | Bytes | Value |
//! |---|---|
//! | 0 | `0x39` |
//! | 1 | sequence in the high nibble, shared with `0x31` and `0x32` |
//! | 2, 3 | packet `0x91`, length 6 |
//! | 4 | `0x7E` (no microphone stream back) |
//! | 5..9 | 48 |
//! | 9 | block counter, +2 each report |
//! | 10, 11 | packet `0xD2` (haptics), length 64 |
//! | 12..140 | 64 stereo frames, signed 8-bit, 3 kHz, as in `0x32` |
//! | 140, 141 | packet `0xD3` (speaker), length 200 |
//! | 142..542 | two 480-frame Opus packets, 48 kHz stereo, 160 kbit/s CBR |
//! | 543..547 | CRC-32 seeded with `0xA2`, little-endian |
//!
//! Found on a standard DualSense (firmware `0x0110002A`):
//!
//! - the pad plays the Opus audio at 45 kHz, not the 48 kHz it is encoded
//!   at, so each report's 1024 mixer frames (48 kHz) are resampled to 960
//!   and encoded as 48 kHz;
//! - nothing plays until an output report `0x31` has routed the pad's audio
//!   to its speaker ([`route_report`]), as the console does;
//! - the audio goes to the headphone jack in packet `0x14` instead of the
//!   speaker's `0x13`, whatever the route: the route's output path doesn't
//!   move it;
//! - other output reports need at least [`OTHER_REPORT_GAP`] between them
//!   while `0x39` streams, or the speaker drops out.

use std::time::{Duration, Instant};

/// Report `0x39`'s length, CRC included.
pub(super) const REPORT_LEN: usize = 547;
/// Speaker frames per report at the pad's 45 kHz, in two Opus packets.
const FRAMES: usize = 960;
const OPUS_FRAMES: usize = 480;
const OPUS_BYTES: usize = 200;
/// The speaker stops being sent this long after its last sound.
const IDLE: Duration = Duration::from_secs(1);
/// Below this a sample counts as silence.
const AUDIBLE: f32 = 1.0e-4;
/// The least time between the pad reader's own output reports while `0x39`
/// streams.
pub(super) const OTHER_REPORT_GAP: Duration = Duration::from_millis(50);

/// CRC-32 (IEEE) of `0xA2` then `data`, as the pad's Bluetooth output reports carry it.
fn crc32_a2(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in std::iter::once(&0xA2u8).chain(data) {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

/// Output report `0x31` that routes the pad's audio, padded to `length`, as
/// [`super::playstation`] does a wired pad: to its headphone jack (output
/// path 0, headphone volume `0x64`) when `jack`, else to its speaker at full
/// volume (output path 3, speaker volume `0x64`, speaker preamp 2). Over
/// USB Windows sets the headphone volume; over Bluetooth nothing else does.
pub(super) fn route_report(seq: u8, length: usize, jack: bool) -> Vec<u8> {
    let mut r = vec![0u8; 78];
    r[0] = 0x31;
    r[1] = (seq & 0x0F) << 4;
    r[2] = 0x10;
    let c = 3;
    if jack {
        r[c] = 0x80 | 0x10; // valid_flag0: audio control, headphone volume
        r[c + 4] = 0x64; // headphone volume
        r[c + 7] = 0x00; // audio control: output path = headphone jack
    } else {
        r[c] = 0x80 | 0x20; // valid_flag0: audio control, speaker volume
        r[c + 1] = 0x80; // valid_flag1: audio control 2
        r[c + 5] = 0x64; // speaker volume
        r[c + 7] = 0x30; // audio control: output path = speaker
        r[c + 37] = 0x02; // audio control 2: speaker preamp gain
    }
    let crc = crc32_a2(&r[..74]);
    r[74..78].copy_from_slice(&crc.to_le_bytes());
    r.resize(length.max(78), 0);
    r
}

/// Report `0x39`: the haptic `frames` and, when given, the Opus packets for
/// the speaker, or for the headphone jack when `jack`.
pub(super) fn report(
    seq: u8,
    counter: u8,
    frames: &[[i8; 2]; super::bt_haptics::REPORT_FRAMES],
    opus: Option<&[u8; 2 * OPUS_BYTES]>,
    jack: bool,
) -> [u8; REPORT_LEN] {
    let mut r = [0u8; REPORT_LEN];
    r[0] = 0x39;
    r[1] = (seq & 0x0F) << 4;
    r[2] = 0x91;
    r[3] = 6;
    r[4] = 0x7E;
    r[5..9].fill(48);
    r[9] = counter;
    r[10] = 0xD2;
    r[11] = 64;
    for (i, frame) in frames.iter().enumerate() {
        r[12 + 2 * i] = frame[0] as u8;
        r[13 + 2 * i] = frame[1] as u8;
    }
    if let Some(opus) = opus {
        r[140] = if jack { 0xD4 } else { 0xD3 };
        r[141] = OPUS_BYTES as u8;
        r[142..142 + 2 * OPUS_BYTES].copy_from_slice(opus);
    }
    let crc = crc32_a2(&r[..REPORT_LEN - 4]);
    r[REPORT_LEN - 4..].copy_from_slice(&crc.to_le_bytes());
    r
}

/// The `Pad` group's frames for one report (1024 at 48 kHz, mono on both
/// sides) to 960 stereo frames (linear), times `gain`, interleaved. Whether
/// any of them is audible.
fn resample(input: &[[f32; 2]], gain: f32, out: &mut [f32; 2 * FRAMES]) -> bool {
    let last = input.len().saturating_sub(1);
    let step = input.len() as f32 / FRAMES as f32;
    let mut any = false;
    for i in 0..FRAMES {
        let pos = i as f32 * step;
        let at = pos as usize;
        let frac = pos - at as f32;
        let a = input.get(at.min(last)).map_or(0.0, |f| f[0]);
        let b = input.get((at + 1).min(last)).map_or(0.0, |f| f[0]);
        let v = ((a + (b - a) * frac) * gain).clamp(-1.0, 1.0);
        let v = if v.is_finite() { v } else { 0.0 };
        any |= v.abs() >= AUDIBLE;
        out[2 * i] = v;
        out[2 * i + 1] = v;
    }
    any
}

/// One Bluetooth pad's speaker stream: whether it plays, and its encoder.
pub(super) struct Speaker {
    encoder: Option<larp_opus::Encoder>,
    failed: bool,
    pcm: Box<[f32; 2 * FRAMES]>,
    opus: [u8; 2 * OPUS_BYTES],
    last_sound: Option<Instant>,
    /// Where the pad's audio was last routed on this connection: `Some(true)`
    /// the headphone jack, `Some(false)` the speaker, `None` not yet.
    pub(super) routed: Option<bool>,
}

impl Speaker {
    pub(super) fn new() -> Self {
        Self {
            encoder: None,
            failed: false,
            pcm: Box::new([0.0; 2 * FRAMES]),
            opus: [0; 2 * OPUS_BYTES],
            last_sound: None,
            routed: None,
        }
    }

    /// Whether the speaker can still play on this connection: no Opus
    /// encoder failure, no refused `0x39` or routing report.
    pub(super) fn usable(&self) -> bool {
        !self.failed
    }

    /// The pad refused this connection's speaker reports: the writer goes
    /// back to `0x32` and route 6 back to the TV.
    pub(super) fn give_up(&mut self) {
        self.failed = true;
    }

    /// Forgets the last sound (the stream stopped or changed hands).
    pub(super) fn reset(&mut self) {
        self.last_sound = None;
    }

    /// Takes one report's `Pad` frames. The Opus packets to send, or `None`
    /// once the speaker was quiet for [`IDLE`] (the writer goes back to `0x32`).
    pub(super) fn encode(&mut self, frames: &[[f32; 2]], gain: f32) -> Option<&[u8; 2 * OPUS_BYTES]> {
        let now = Instant::now();
        if resample(frames, gain, &mut self.pcm) {
            self.last_sound = Some(now);
        }
        if !self.last_sound.is_some_and(|t| now - t < IDLE) || self.failed {
            return None;
        }
        if self.encoder.is_none() {
            match larp_opus::Encoder::new_cbr(48_000, 2, (OPUS_BYTES * 8 * 100) as i32, 5) {
                Ok(encoder) => self.encoder = Some(encoder),
                Err(error) => {
                    tracing::warn!(error = error.0, "DualSense speaker: no Opus encoder, the speaker stays off over Bluetooth");
                    self.failed = true;
                    return None;
                }
            }
        }
        let encoder = self.encoder.as_mut()?;
        for k in 0..2 {
            let pcm = &self.pcm[k * 2 * OPUS_FRAMES..(k + 1) * 2 * OPUS_FRAMES];
            let out = &mut self.opus[k * OPUS_BYTES..(k + 1) * OPUS_BYTES];
            match encoder.encode(pcm, OPUS_FRAMES, out) {
                Ok(n) => out[n.min(OPUS_BYTES)..].fill(0),
                Err(_) => return None,
            }
        }
        Some(&self.opus)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_route_report_selects_the_speaker_or_the_jack_with_its_crc() {
        let r = route_report(5, 547, false);
        assert_eq!(r.len(), 547);
        assert_eq!(&r[..4], &[0x31, 0x50, 0x10, 0xA0]);
        assert_eq!(r[3 + 5], 0x64);
        assert_eq!(r[3 + 7], 0x30);
        assert_eq!(r[3 + 37], 0x02);
        assert_eq!(&r[74..78], &crc32_a2(&r[..74]).to_le_bytes());
        let r = route_report(6, 547, true);
        assert_eq!(&r[..5], &[0x31, 0x60, 0x10, 0x90, 0x00]);
        assert_eq!((r[3 + 4], r[3 + 5], r[3 + 7], r[3 + 37]), (0x64, 0, 0, 0));
        assert_eq!(&r[74..78], &crc32_a2(&r[..74]).to_le_bytes());
    }

    #[test]
    fn a_report_carries_the_haptics_and_the_speaker_when_given() {
        let frames = [[7i8, -7]; super::super::bt_haptics::REPORT_FRAMES];
        let r = report(3, 10, &frames, None, false);
        assert_eq!(&r[..12], &[0x39, 0x30, 0x91, 6, 0x7E, 48, 48, 48, 48, 10, 0xD2, 64]);
        assert_eq!((r[12], r[13] as i8), (7, -7));
        assert_eq!(r[140], 0);
        assert_eq!(&r[543..], &crc32_a2(&r[..543]).to_le_bytes());
        let opus = [9u8; 400];
        let r = report(15, 12, &frames, Some(&opus), false);
        assert_eq!(r[1], 0xF0);
        assert_eq!(&r[140..142], &[0xD3, 200]);
        assert_eq!(&r[142..542], &opus[..]);
        assert_eq!(r[542], 0);
        let r = report(0, 14, &frames, Some(&opus), true);
        assert_eq!(&r[140..142], &[0xD4, 200]);
    }

    #[test]
    fn the_crc_matches_the_one_the_haptics_reports_carry() {
        let frames = [[0i8; 2]; super::super::bt_haptics::REPORT_FRAMES];
        let ours = super::super::bt_haptics::report(0, 0, &frames);
        let len = ours.len();
        assert_eq!(&ours[len - 4..], &crc32_a2(&ours[..len - 4]).to_le_bytes());
    }

    #[test]
    fn a_report_s_audio_is_resampled_to_960_stereo_frames() {
        let input: Vec<[f32; 2]> = (0..1024).map(|i| [i as f32 / 2048.0, 0.0]).collect();
        let mut out = [0.0f32; 2 * FRAMES];
        assert!(resample(&input, 1.0, &mut out));
        assert_eq!(out[0], 0.0);
        assert_eq!(out[2 * 959], out[2 * 959 + 1]);
        let last = 959.0 * (1024.0 / 960.0) / 2048.0;
        assert!((out[2 * 959] - last).abs() < 1e-3);
        assert!(!resample(&[[0.0; 2]; 1024], 1.0, &mut out));
    }

    #[test]
    fn silence_sends_no_speaker_audio() {
        let mut speaker = Speaker::new();
        assert!(speaker.encode(&[[0.0; 2]; 1024], 1.0).is_none());
    }
}
