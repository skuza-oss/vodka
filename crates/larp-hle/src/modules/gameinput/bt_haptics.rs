//! DualSense haptics over Bluetooth: the `PadHaptics` submix that
//! [`super::haptics`] plays on the pad's USB audio endpoint, sent instead as
//! HID output report `0x32` when the pad is connected over Bluetooth, where
//! Windows makes no audio endpoint for it.
//!
//! Report `0x32` (142 bytes; Sony does not document it, the layout is the one
//! the PS5 sends, as DS5Dongle, chiaki-ng and ds5-bt-haptics write it):
//!
//! | Bytes | Value |
//! |---|---|
//! | 0 | `0x32` |
//! | 1 | sequence in the high nibble, shared with the pad's `0x31` reports |
//! | 2, 3 | packet `0x11` (bit 7 set), length 4 |
//! | 4 | audio flags `0x66` |
//! | 5, 6 | the pad's audio buffer length, 48 |
//! | 7 | block counter: +1 for each block sent |
//! | 8, 9 | packet `0x12` (bit 7 set; bit 6 for two blocks), length 64 |
//! | 10.. | the blocks: 32 stereo frames each, signed 8-bit, 3 kHz |
//! | 138..142 | CRC-32 seeded with `0xA2`, little-endian, as in `0x31` |
//!
//! Two blocks (64 frames, 21.33 ms) go in each report. The submix is
//! low-pass filtered and taken down from 48 kHz to 3 kHz ([`Decimator`]);
//! the actuators reproduce little above 1.5 kHz anyway.
//!
//! A `0x31` report with `COMPATIBLE_VIBRATION | HAPTICS_SELECT` in its first
//! flags byte turns the actuators to rumble emulation and silences these
//! samples, so while they stream the reader sends its `0x31` reports without
//! those bits or motor speeds ([`for_audio_haptics`]), and the title's rumble
//! is played on the actuators instead ([`super::bt_mix::Mixer`]): the heavy (low)
//! motor on the left actuator, the light (high) one on the right.

/// Rate of the samples the pad takes.
pub(super) const RATE: u32 = 3_000;
/// The submix's rate over [`RATE`].
pub(super) const DECIMATE: usize = 16;
/// Stereo frames in one block.
pub(super) const BLOCK_FRAMES: usize = 32;
/// Blocks in one report.
pub(super) const BLOCKS: usize = 2;
/// Stereo frames in one report, and the submix frames they come from.
pub(super) const REPORT_FRAMES: usize = BLOCK_FRAMES * BLOCKS;
pub(super) const SOURCE_FRAMES: usize = REPORT_FRAMES * DECIMATE;
/// How long one report plays (64 / 3000 s).
pub(super) const PERIOD_NS: u64 = REPORT_FRAMES as u64 * 1_000_000_000 / RATE as u64;
/// Report `0x32`'s length, CRC included.
pub(super) const REPORT_LEN: usize = 142;
/// Reports of silence sent after the last sound, so the actuators stop
/// cleanly, before the stream pauses until the next one.
pub(super) const TAIL_REPORTS: u32 = 4;
/// Below this a sample counts as silence (half a step of 8 bits).
const AUDIBLE: f32 = 1.0 / 256.0;

/// Taps of the low-pass filter in front of the decimation.
const TAPS: usize = 95;
/// Its cutoff, below the 1.5 kHz the 3 kHz samples can hold.
const CUTOFF_HZ: f32 = 1_300.0;
/// The rate it runs at.
const SOURCE_RATE: f32 = 48_000.0;

/// A low-pass FIR (windowed sinc, Blackman window) that keeps one stereo
/// frame of every [`DECIMATE`].
pub(super) struct Decimator {
    taps: [f32; TAPS],
    history: [[f32; 2]; TAPS],
    /// Where the next frame goes in `history`.
    at: usize,
    /// Frames since the last one kept.
    phase: usize,
}

impl Decimator {
    pub(super) fn new() -> Self {
        let mut taps = [0f32; TAPS];
        let middle = (TAPS - 1) as f32 / 2.0;
        let fc = CUTOFF_HZ / SOURCE_RATE;
        for (i, tap) in taps.iter_mut().enumerate() {
            let x = i as f32 - middle;
            let sinc = if x == 0.0 {
                2.0 * fc
            } else {
                (2.0 * std::f32::consts::PI * fc * x).sin() / (std::f32::consts::PI * x)
            };
            let w = 2.0 * std::f32::consts::PI * i as f32 / (TAPS - 1) as f32;
            let blackman = 0.42 - 0.5 * w.cos() + 0.08 * (2.0 * w).cos();
            *tap = sinc * blackman;
        }
        // Unity gain at 0 Hz.
        let sum: f32 = taps.iter().sum();
        for tap in &mut taps {
            *tap /= sum;
        }
        Self {
            taps,
            history: [[0.0; 2]; TAPS],
            at: 0,
            phase: 0,
        }
    }

    /// Takes one 48 kHz frame; every [`DECIMATE`]th call returns the
    /// filtered 3 kHz frame.
    pub(super) fn push(&mut self, frame: [f32; 2]) -> Option<[f32; 2]> {
        self.history[self.at] = frame;
        self.at = (self.at + 1) % TAPS;
        self.phase += 1;
        if self.phase < DECIMATE {
            return None;
        }
        self.phase = 0;
        let mut out = [0f32; 2];
        // The oldest frame is at `self.at`; the filter is symmetric, so the
        // order of the taps does not matter.
        for (k, tap) in self.taps.iter().enumerate() {
            let h = self.history[(self.at + k) % TAPS];
            out[0] += tap * h[0];
            out[1] += tap * h[1];
        }
        Some(out)
    }
}

/// Only the title's waveform can start a stream. An overlapping motor is
/// mixed once, after the FIR. On a held motor, go back to HID as soon as
/// the waveform has drained instead of generating a motor-only stream.
pub(super) struct Wave {
    filter: Decimator,
    mixer: super::bt_mix::Mixer,
    tail: u32,
}

impl Wave {
    pub(super) fn new() -> Self {
        Self {
            filter: Decimator::new(),
            mixer: Default::default(),
            tail: 0,
        }
    }

    pub(super) fn reset(&mut self) {
        self.filter.history.fill([0.0; 2]);
        self.filter.at = 0;
        self.filter.phase = 0;
        self.mixer = Default::default();
        self.tail = 0;
    }

    pub(super) fn render(
        &mut self,
        source: &[[f32; 2]; SOURCE_FRAMES],
        gain: f32,
        motors: (u16, u16),
    ) -> Option<[[i8; 2]; REPORT_FRAMES]> {
        let mut frames = [[0.0; 2]; REPORT_FRAMES];
        let mut dest = frames.iter_mut();
        for frame in source {
            let pair = frame.map(|v| if v.is_finite() { v * gain } else { 0.0 });
            if let Some(filtered) = self.filter.push(pair) {
                *dest.next().expect("exact decimation") = filtered;
            }
        }
        debug_assert!(dest.next().is_none());
        if audible(&frames) {
            self.tail = TAIL_REPORTS;
        } else if motors == (0, 0) && self.tail > 0 {
            self.tail -= 1;
        } else {
            // Preserve the FIR: an impulse in the very last source frame
            // can first become audible at the start of the next report.
            self.mixer = Default::default();
            self.tail = 0;
            return None;
        }
        Some(self.mixer.mix(&frames, motors))
    }
}

impl Wave {
    /// The report's frames while the speaker keeps the stream going and the
    /// haptics have nothing: the title's rumble alone, on the actuators, as
    /// the pad in haptics mode ignores its motors.
    pub(super) fn motors_only(&mut self, motors: (u16, u16)) -> [[i8; 2]; REPORT_FRAMES] {
        self.tail = 0;
        self.mixer.mix(&[[0.0; 2]; REPORT_FRAMES], motors)
    }
}

/// Whether any of `frames` is louder than silence.
pub(super) fn audible(frames: &[[f32; 2]]) -> bool {
    frames
        .iter()
        .any(|f| f[0].abs() > AUDIBLE || f[1].abs() > AUDIBLE)
}

/// Report `0x32` carrying `frames` (interleaved left, right), with the
/// pad's sequence `seq` (0..=15) and block counter `counter` (that of the
/// first block).
pub(super) fn report(seq: u8, counter: u8, frames: &[[i8; 2]; REPORT_FRAMES]) -> [u8; REPORT_LEN] {
    let mut r = [0u8; REPORT_LEN];
    r[0] = 0x32;
    r[1] = (seq & 0x0F) << 4;
    r[2] = 0x11 | 0x80;
    r[3] = 4;
    r[4] = 0x66;
    r[5] = 48;
    r[6] = 48;
    r[7] = counter;
    r[8] = 0x12 | 0x80 | if BLOCKS == 2 { 0x40 } else { 0 };
    r[9] = (BLOCK_FRAMES * 2) as u8;
    for (i, [left, right]) in frames.iter().enumerate() {
        r[10 + 2 * i] = *left as u8;
        r[11 + 2 * i] = *right as u8;
    }
    let crc = super::playstation::crc32(&[&[0xA2], &r[..REPORT_LEN - 4]]);
    r[REPORT_LEN - 4..].copy_from_slice(&crc.to_le_bytes());
    r
}

/// A DualSense Bluetooth `0x31` report rewritten for streamed haptics: the
/// rumble-emulation bits (`COMPATIBLE_VIBRATION | HAPTICS_SELECT`) and the
/// motor speeds cleared, sequence `seq`, and the CRC made again. Anything
/// else (a USB report, a DualShock 4's) is left as it is.
pub(super) fn for_audio_haptics(report: &mut [u8], seq: u8) {
    if report.len() < 78 || report[0] != 0x31 {
        return;
    }
    report[3] &= !0x03;
    report[5] = 0;
    report[6] = 0;
    report[41] &= !0x04; // COMPATIBLE_VIBRATION2
    sequence_state(report, seq);
}

/// State reports in hardware mode also share the sequence. Keep their motors.
pub(super) fn sequence_state(report: &mut [u8], seq: u8) {
    if report.len() < 78 || report[0] != 0x31 {
        return;
    }
    report[1] = (seq & 0x0F) << 4;
    let crc = super::playstation::crc32(&[&[0xA2], &report[..74]]);
    report[74..78].copy_from_slice(&crc.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_holds_two_blocks_with_its_headers_and_crc() {
        let mut frames = [[0i8; 2]; REPORT_FRAMES];
        for (i, f) in frames.iter_mut().enumerate() {
            *f = [i as i8, -(i as i8)];
        }
        let r = report(0x1F, 200, &frames);
        assert_eq!(r.len(), 142);
        assert_eq!(
            &r[..10],
            &[0x32, 0xF0, 0x91, 4, 0x66, 48, 48, 200, 0xD2, 64]
        );
        assert_eq!(r[10], 0);
        assert_eq!(r[12], 1);
        assert_eq!(r[13], (-1i8) as u8);
        assert_eq!(r[10 + 2 * 63], 63);
        assert_eq!(r[11 + 2 * 63], (-63i8) as u8);
        let crc = super::super::playstation::crc32(&[&[0xA2], &r[..138]]);
        assert_eq!(&r[138..], &crc.to_le_bytes());
    }

    #[test]
    fn the_crc_matches_the_one_sony_s_reports_carry() {
        // The CRC-32 state after the header byte 0xA2 alone is 0xEADA2D49
        // inverted (the seed ds5-bt-haptics starts from).
        let mut crc = !0u32;
        crc ^= 0xA2;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
        assert_eq!(crc, !0xEADA_2D49);
    }

    #[test]
    fn a_0x31_report_loses_its_rumble_bits_and_motors_and_keeps_the_rest() {
        let mut r = super::super::playstation::rumble_report_with_lightbar(
            super::super::playstation::Sony::DualSense,
            true,
            547,
            0xFFFF,
            0x8000,
            Default::default(),
            Some([1, 2, 3]),
        );
        assert_eq!(r[3] & 0x03, 0x03);
        for_audio_haptics(&mut r, 5);
        assert_eq!(r[1], 0x50);
        assert_eq!(r[3] & 0x03, 0);
        assert_eq!((r[5], r[6]), (0, 0));
        assert_eq!(r[4] & 0x04, 0x04, "the light bar stays");
        let crc = super::super::playstation::crc32(&[&[0xA2], &r[..74]]);
        assert_eq!(&r[74..78], &crc.to_le_bytes());
        assert_eq!(r.len(), 547);
        let mut usb = vec![0x02u8; 48];
        for_audio_haptics(&mut usb, 5);
        assert!(usb.iter().all(|&b| b == 0x02), "a USB report is left alone");
    }

    #[test]
    fn the_decimator_keeps_one_frame_in_sixteen_and_passes_low_tones() {
        let mut d = Decimator::new();
        let mut kept = Vec::new();
        // 200 Hz at 48 kHz, one second.
        for n in 0..48_000 {
            let s = (2.0 * std::f32::consts::PI * 200.0 * n as f32 / SOURCE_RATE).sin();
            if let Some(f) = d.push([s, -s]) {
                kept.push(f);
            }
        }
        assert_eq!(kept.len(), 3_000);
        let peak = kept[100..].iter().map(|f| f[0].abs()).fold(0.0, f32::max);
        assert!((0.95..=1.05).contains(&peak), "200 Hz kept at {peak}");
        assert!(
            kept[100..].iter().all(|f| (f[0] + f[1]).abs() < 1e-5),
            "channels stay apart"
        );
    }

    #[test]
    fn the_decimator_stops_tones_the_pad_cannot_hold() {
        let mut d = Decimator::new();
        let mut peak = 0f32;
        // 2.9 kHz would fold to 100 Hz at 3 kHz.
        for n in 0..48_000 {
            let s = (2.0 * std::f32::consts::PI * 2_900.0 * n as f32 / SOURCE_RATE).sin();
            if let Some(f) = d.push([s, s]) {
                if n > 4_800 {
                    peak = peak.max(f[0].abs());
                }
            }
        }
        assert!(peak < 0.01, "2.9 kHz left at {peak}");
    }

    #[test]
    fn motors_alone_stay_on_hardware_and_return_after_the_fir_drains() {
        let mut wave = Wave::new();
        let mut src = [[0.0; 2]; SOURCE_FRAMES];
        let motors = (u16::MAX, 0);
        assert!(wave.render(&src, 1.0, motors).is_none());
        src[SOURCE_FRAMES - 1] = [0.0, 1.0];
        wave.render(&src, 1.0, motors);
        src.fill([0.0; 2]);
        let pcm = wave.render(&src, 1.0, motors).unwrap();
        assert!(pcm.iter().any(|p| p[1] != 0));
        assert!(pcm.iter().any(|p| p[0] > 75));
        assert!(wave.render(&src, 1.0, motors).is_none());
        assert!(wave.render(&src, 1.0, (0, 0)).is_none());
    }

    #[test]
    fn mute_or_owner_change_discards_filter_tail_and_motor_ramp() {
        let mut wave = Wave::new();
        let mut src = [[0.2; 2]; SOURCE_FRAMES];
        assert!(wave.render(&src, 1.0, (65535, 0)).is_some());
        wave.reset();
        src.fill([0.0; 2]);
        assert!(wave.render(&src, 1.0, (0, 0)).is_none());
        src.fill([0.0, 0.2]);
        let pcm = wave.render(&src, 1.0, (0, 0)).unwrap();
        assert!(pcm.iter().all(|f| f[0] == 0));
        assert_eq!(pcm.last().unwrap()[1], 26);
    }

    #[test]
    fn state_sequence_preserves_hardware_rumble_until_the_stream_takes_over() {
        let mut r = [0u8; 78];
        r[0] = 0x31;
        r[3] = 0x0e;
        r[41] = 4;
        r[5] = 32;
        sequence_state(&mut r, 15);
        assert_eq!((r[1], r[3], r[5], r[41]), (240, 14, 32, 4));
        let crc = super::super::playstation::crc32(&[&[0xA2], &r[..74]]);
        assert_eq!(&r[74..], &crc.to_le_bytes());
        for_audio_haptics(&mut r, 16);
        assert_eq!((r[1], r[3], r[5], r[41]), (0, 12, 0, 0));
    }

    #[test]
    fn a_report_lasts_its_frames() {
        assert_eq!(SOURCE_FRAMES, 1024);
        assert_eq!(PERIOD_NS, 21_333_333);
        assert!(audible(&[[0.0, 0.01]]));
        assert!(!audible(&[[0.001, -0.001]]));
    }
}
