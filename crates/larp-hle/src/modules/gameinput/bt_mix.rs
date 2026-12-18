//! Mix GameInput motors into an existing 3 kHz DualSense waveform.
//! A transport chooses *when* to stream and applies the title's waveform
//! gain before calling us. No device, timing, queue or speaker state here.

use std::f32::consts::TAU;

const RATE: f32 = 3000.0;
const MOTOR_GAIN: f32 = 0.65;
/// The heavy motor's tone; the light one's is twice it. The pad's own rumble
/// emulation (flag0 `0x03`) plays 60 and 120 Hz at every motor speed, plain
/// sines (a recording of the pad set against one of pure 60 and 120 Hz
/// sines through the haptics shows the same overtones, the shell's).
const HEAVY_HZ: f32 = 60.0;
// One 256-frame mixer tick at 48 kHz, including on a stop.
const RAMP: usize = 16;

#[derive(Default)]
pub(crate) struct Mixer {
    phase: f32,
    levels: [f32; 2],
}

impl Mixer {
    /// One or two blocks of 32 stereo frames. Ramp only the motor levels.
    /// Scaling a tone by each waveform sample's remaining headroom would
    /// introduce unrelated frequencies. The final cast saturates at the rails.
    pub(crate) fn mix<const N: usize>(
        &mut self,
        frames: &[[f32; 2]; N],
        motors: (u16, u16),
    ) -> [[i8; 2]; N] {
        const { assert!(N == 32 || N == 64) };
        let target =
            [motors.0, motors.1].map(|m| f32::from(m) * (MOTOR_GAIN / f32::from(u16::MAX)));
        let block = std::array::from_fn(|i| {
            let t = (i + 1).min(RAMP) as f32 / RAMP as f32;
            let pair = std::array::from_fn(|ch| {
                let level = self.levels[ch] * (1.0 - t) + target[ch] * t;
                let tone = (self.phase * (ch + 1) as f32).sin() * level;
                let sample = frames[i][ch];
                let wave = if sample.is_finite() { sample } else { 0.0 };
                ((wave + tone) * 128.0).round() as i8
            });
            self.phase = (self.phase + TAU * HEAVY_HZ / RATE) % TAU;
            pair
        });
        self.levels = target;
        block
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_short_reports_and_one_long_report_are_identical() {
        let mut short = Mixer::default();
        let mut long = Mixer::default();
        let input = [[0.125, -0.25]; 32];
        for motors in [(65535, 0), (0, 32768), (1, 1), (0, 0)] {
            let a = short.mix(&input, motors);
            let b = short.mix(&input, motors);
            let both = long.mix(&[input[0]; 64], motors);
            assert_eq!(a, both[..32]);
            assert_eq!(b, both[32..]);
        }
    }

    #[test]
    fn signed_stereo_saturates_and_invalid_samples_are_silent() {
        let mut input = [[0.5, -0.25]; 64];
        input[0] = [f32::NAN, f32::INFINITY];
        input[1] = [1.4, -1.4];
        let out = Mixer::default().mix(&input, (0, 0));
        assert_eq!(out[0], [0, 0]);
        assert_eq!(out[1], [127, -128]);
        assert_eq!(out[2], [64, -32]);
    }

    #[test]
    fn a_stop_keeps_the_wave_and_a_reset_keeps_no_motor() {
        let mut mixer = Mixer::default();
        let input = [[0.125, 0.125]; 64];
        let active = mixer.mix(&input, (u16::MAX, 0));
        assert!(active.iter().all(|f| f[1] == 16));
        assert!(active.iter().any(|f| f[0] > 94));
        let stop = mixer.mix(&input, (0, 0));
        assert_ne!(stop[0][0], 16);
        assert!(stop[RAMP - 1..].iter().all(|f| *f == [16, 16]));
        assert_eq!(Mixer::default().mix(&input, (0, 0)), [[16; 2]; 64]);
    }

    #[test]
    fn overlap_keeps_the_source_and_adds_only_the_requested_tones() {
        use std::f64::consts::TAU;
        let mut mixer = Mixer::default();
        let mut samples = Vec::new();
        // Skip the ramp and measure 3.2 seconds, an integer number of cycles.
        for tick in 0..151 {
            let block: [_; 64] = std::array::from_fn(|i| {
                let t = (64 * tick + i) as f64 / f64::from(RATE);
                [(0.6 * (TAU * 200.0 * t).sin()) as f32, 0.0]
            });
            let pcm = mixer.mix(&block, (0x8000, 0x4000));
            if tick > 0 {
                samples.extend(pcm);
            }
        }
        for (channel, hz, expected) in [
            (0, 200.0, 0.60),
            (0, 60.0, 0.325),
            (1, 120.0, 0.1625),
            (0, 150.0, 0.0),
            (0, 330.0, 0.0),
            (0, 120.0, 0.0),
            (1, 60.0, 0.0),
            (1, 200.0, 0.0),
        ] {
            let (mut x, mut y) = (0.0, 0.0);
            for (i, pair) in samples.iter().enumerate() {
                let (sin, cos) = (TAU * hz * i as f64 / f64::from(RATE)).sin_cos();
                let v = f64::from(pair[channel]) / 128.0;
                x += v * cos;
                y += v * sin;
            }
            let actual = 2.0 * x.hypot(y) / samples.len() as f64;
            assert!(
                (actual - expected).abs() < 0.003,
                "ch {channel}, {hz} Hz: {actual}"
            );
        }
    }
}
