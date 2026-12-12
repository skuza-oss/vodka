use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Mode {
    pub id: u32,
    pub count: u32,
    pub ui: bool,
    pub drs: bool,
}

impl Mode {
    pub const DYNAMIC: u32 = 3;

    pub fn key(self) -> u32 {
        self.id << 8 | self.count << 2 | u32::from(self.drs) << 1 | u32::from(self.ui)
    }

    pub fn fallback(mut self, requested: Self) -> Option<Self> {
        if self.drs {
            self.drs = false;
        } else if self.ui {
            self.ui = false;
            self.drs = requested.drs;
        } else {
            if self.id == Self::DYNAMIC {
                self.id = 1;
            } else if self.count > 1 {
                self.count -= 1;
            } else {
                return None;
            }
            // A driver refusing 4x can still support both options at 2x.
            self.ui = requested.ui;
            self.drs = requested.drs;
        }
        Some(self)
    }

    pub fn decode(key: u32) -> Self {
        Self {
            id: key >> 8,
            count: (key >> 2) & 63,
            ui: key & 1 != 0,
            drs: key & 2 != 0,
        }
    }
}

#[derive(Default)]
pub(super) struct Recovery {
    since: Option<Instant>,
    attempts: u8,
    pub(super) ceiling: Option<u32>,
}

#[derive(Debug, PartialEq)]
pub(super) enum Action {
    Keep,
    Rearm,
    Reduce(u32),
}

impl Recovery {
    pub(super) fn pause(&mut self) {
        self.since = None;
    }

    pub(super) fn observe(
        &mut self,
        now: Instant,
        count: u32,
        state: Option<(u32, u32)>,
        dynamic: bool,
    ) -> Action {
        let (status, presented) = state.unwrap_or((u32::MAX, 0));
        // Dynamic MFG may legitimately run at 1x when the display is saturated.
        if status == 0 && (presented > 1 || (dynamic && presented == 1)) {
            self.since = None;
            self.attempts = 0;
            return Action::Keep;
        }
        let since = self.since.get_or_insert(now);
        let delay = if self.attempts >= 3 { 15 } else { 2 };
        if now.duration_since(*since) < Duration::from_secs(delay) {
            return Action::Keep;
        }
        self.since = Some(now);
        self.attempts = self.attempts.saturating_add(1);
        if self.attempts >= 2 && count > 1 && !dynamic {
            self.ceiling = Some(count - 1);
            self.attempts = 0;
            Action::Reduce(count - 1)
        } else {
            Action::Rearm
        }
    }
}

fn finite_motion(scale: [f32; 2], jitter: [f32; 2]) -> bool {
    scale.into_iter().chain(jitter).all(f32::is_finite)
}

fn ngx_motion(scale: [f32; 2], jitter: [f32; 2]) -> ([f32; 2], [f32; 2]) {
    let scale = scale.map(|v| if v.is_finite() && v != 0.0 { v } else { 1.0 });
    let jitter = jitter.map(|v| if v.is_finite() { v } else { 0.0 });
    (scale, jitter)
}

pub(super) fn motion(scale: [f32; 2], size: [u32; 2], jitter: [f32; 2]) -> Option<[f32; 2]> {
    if size.contains(&0) || !finite_motion(scale, jitter) {
        return None;
    }
    let (scale, _) = ngx_motion(scale, jitter);
    Some([0, 1].map(|i| scale[i] / size[i] as f32))
}

#[derive(Clone, Copy, Default)]
pub(crate) struct History {
    axes: Option<[[f32; 3]; 4]>,
    negative: Option<[bool; 2]>,
    pub invalid_motion: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Motion {
    pub scale: [f32; 2],
    pub jitter: [f32; 2],
    pub history: History,
}

impl Motion {
    pub(crate) fn evaluate(
        scale: [f32; 2],
        jitter: [f32; 2],
        axes: Option<[[f32; 3]; 4]>,
        guard: bool,
    ) -> Self {
        let mut invalid_motion = !finite_motion(scale, jitter);
        let (scale, mut jitter) = ngx_motion(scale, jitter);
        if guard {
            // The title queries a centered Halton sequence. Allow up to a full render pixel.
            for offset in &mut jitter {
                if offset.abs() > 1.0 {
                    *offset = 0.0;
                    invalid_motion = true;
                }
            }
        }
        Self {
            scale,
            jitter,
            history: History {
                axes,
                negative: guard.then(|| scale.map(f32::is_sign_negative)),
                invalid_motion,
            },
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Discontinuity {
    CameraCut,
    Motion,
}

impl History {
    pub(crate) fn advance(&mut self, next: Self) -> Option<Discontinuity> {
        let previous = std::mem::replace(self, next);
        if previous.invalid_motion || next.invalid_motion {
            return Some(Discontinuity::Motion);
        }
        if previous.axes.zip(next.axes).is_some_and(|(a, b)| cut(a, b)) {
            return Some(Discontinuity::CameraCut);
        }
        previous
            .negative
            .zip(next.negative)
            .filter(|(a, b)| a != b)
            .map(|_| Discontinuity::Motion)
    }
}

pub(crate) fn needs_reset(last: u64, dispatch: u64, reset: bool) -> bool {
    reset || last == 0 || last.checked_add(1) != Some(dispatch)
}

pub(super) fn cut(previous: [[f32; 3]; 4], current: [[f32; 3]; 4]) -> bool {
    let forward = (0..3).map(|i| previous[2][i] * current[2][i]).sum::<f32>();
    let distance_sq = (0..3)
        .map(|i| (previous[3][i] - current[3][i]).powi(2))
        .sum::<f32>();
    forward < 0.0 || distance_sq > 50.0 * 50.0
}

#[derive(Clone, Copy)]
pub(crate) struct Load {
    pub frame_ms: f64,
    pub busy_percent: f64,
    pub prep_ms: f64,
    pub gpu_wait_ms: f64,
}

#[derive(Default)]
pub(super) struct Scale {
    trend: i8,
    hold: u8,
    pub(super) steps: u32,
}

impl Scale {
    pub(super) fn interrupted(&mut self) {
        self.trend = 0;
    }

    // One sample per second. Each step costs a title render-target reset.
    pub(super) fn update(&mut self, budget: f64, load: Load) -> bool {
        let Load {
            frame_ms: ms,
            busy_percent: busy,
            prep_ms: cpu,
            gpu_wait_ms: wait,
        } = load;
        if self.hold > 0 {
            self.hold -= 1;
            return false;
        }
        if ms > budget * 1.06 && busy > 93.0 && cpu < budget * 0.85 && wait > 0.3 {
            self.trend = self.trend.max(0) + 1;
        } else if ms <= budget * 1.02 && busy < 78.0 {
            self.trend = self.trend.min(0) - 1;
        } else {
            self.trend = 0;
        }
        let before = self.steps;
        if self.trend >= 4 {
            self.steps = (before + 1).min(3);
        } else if self.trend <= -8 {
            self.steps = before.saturating_sub(1);
        } else {
            return false;
        }
        self.trend = 0;
        if before == self.steps {
            return false;
        }
        self.hold = 12;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_round_trip_without_aliasing_the_uninitialized_key() {
        for id in [0, 1, Mode::DYNAMIC] {
            for count in 1..=3 {
                for ui in [true, false] {
                    for drs in [false, true] {
                        let mode = Mode { id, count, ui, drs };
                        assert_ne!(mode.key(), 0);
                        assert_eq!(Mode::decode(mode.key()), mode);
                    }
                }
            }
        }
    }

    #[test]
    fn optional_features_can_fall_back_to_fixed_2x() {
        let start = Mode {
            id: Mode::DYNAMIC,
            count: 3,
            ui: true,
            drs: true,
        };
        let without_drs = start.fallback(start).unwrap();
        assert_eq!(
            without_drs,
            Mode {
                drs: false,
                ..start
            }
        );
        let modes: Vec<_> = std::iter::successors(Some(start), |m| m.fallback(start)).collect();
        assert_eq!(modes.len(), 16);
        let cached = Mode {
            id: 1,
            count: 1,
            ..start
        };
        let accepted = modes.iter().find(|mode| mode.key() == cached.key());
        assert_eq!(accepted, Some(&cached));
        assert_eq!(
            modes[15],
            Mode {
                id: 1,
                count: 1,
                ui: false,
                drs: false
            }
        );
    }

    #[test]
    fn unavailable_state_is_not_a_healthy_dynamic_frame() {
        let mut r = Recovery::default();
        let now = Instant::now();
        assert_eq!(r.observe(now, 1, None, true), Action::Keep);
        assert_eq!(
            r.observe(now + Duration::from_secs(2), 1, None, true),
            Action::Rearm
        );
    }

    #[test]
    fn stalls_depend_on_elapsed_time_and_recover_at_a_lower_multiplier() {
        let start = Instant::now();
        for fps in [30, 60, 90, 144] {
            let mut r = Recovery::default();
            for frame in 0..2 * fps {
                assert_eq!(
                    r.observe(
                        start + Duration::from_secs_f64(frame as f64 / fps as f64),
                        3,
                        Some((0, 1)),
                        false
                    ),
                    Action::Keep
                );
            }
            assert_eq!(
                r.observe(start + Duration::from_secs(2), 3, Some((0, 1)), false),
                Action::Rearm
            );
            assert_eq!(
                r.observe(start + Duration::from_secs(4), 3, Some((0, 1)), false),
                Action::Reduce(2)
            );
            assert_eq!(
                r.observe(start + Duration::from_secs(5), 2, Some((0, 3)), false),
                Action::Keep
            );
            r.pause();
            assert_eq!(
                r.observe(start + Duration::from_secs(60), 2, None, false),
                Action::Keep
            );
            assert_eq!(r.ceiling, Some(2));
        }
    }

    #[test]
    fn dynamic_can_stop_interpolating_without_triggering_a_restart() {
        let mut r = Recovery::default();
        let now = Instant::now();
        for sec in 0..60 {
            assert_eq!(
                r.observe(now + Duration::from_secs(sec), 1, Some((0, 1)), true),
                Action::Keep
            );
        }
    }

    #[test]
    fn normalize_signed_vectors_and_reject_invalid_constants() {
        assert_eq!(
            motion([-2.0, 4.0], [100, 100], [0.0; 2]),
            Some([-0.02, 0.04])
        );
        assert_eq!(motion([0.0; 2], [0, 1080], [0.0; 2]), None);
        assert_eq!(motion([1.0; 2], [1920, 1080], [f32::NAN, 0.0]), None);
    }

    #[test]
    fn preserve_signed_motion_and_replace_only_invalid_components() {
        let scale = [-1920.0, f32::INFINITY];
        let jitter = [f32::NAN, -0.375];
        assert!(!finite_motion(scale, jitter));
        assert_eq!(ngx_motion(scale, jitter), ([-1920.0, 1.0], [0.0, -0.375]));
        assert_eq!(motion(scale, [1920, 1080], jitter), None);
        assert!(finite_motion([0.0, -1080.0], [0.375, -0.25]));
        assert_eq!(
            ngx_motion([0.0, -1080.0], [0.375, -0.25]),
            ([1.0, -1080.0], [0.375, -0.25])
        );
    }

    #[test]
    fn guard_tracks_axis_signs_across_dynamic_resolution_and_jitter_phases() {
        let mut history = History::default();
        for (scale, jitter, reset) in [
            ([-1920.0, 1080.0], [0.25, -0.5], false),
            ([-1280.0, 720.0], [-0.5, 0.375], false),
            ([1280.0, 720.0], [0.0, 0.25], true),
            ([1920.0, 1080.0], [-0.25, 0.5], false),
            ([1920.0, -1080.0], [0.125, -0.25], true),
            ([1920.0, -1080.0], [-0.375, 0.0], false),
        ] {
            let sample = Motion::evaluate(scale, jitter, None, true);
            assert_eq!(sample.scale, scale);
            assert_eq!(sample.jitter, jitter);
            assert!(!sample.history.invalid_motion);
            assert_eq!(
                history.advance(sample.history),
                reset.then_some(Discontinuity::Motion)
            );
        }
    }

    #[test]
    fn guard_rejects_outliers_and_preserves_the_next_clean_sample() {
        let good = Motion::evaluate([-0.0, -1080.0], [1.0, -1.0], None, true);
        assert_eq!(good.scale, [1.0, -1080.0]);
        assert_eq!(good.jitter, [1.0, -1.0]);
        assert_eq!(
            motion(good.scale, [2, 1080], good.jitter),
            Some([0.5, -1.0])
        );
        let mut history = good.history;
        for offset in [-1.01, 4.0, f32::NAN, f32::INFINITY] {
            let bad = Motion::evaluate(good.scale, [0.25, offset], None, true);
            assert_eq!(bad.jitter, [0.25, 0.0]);
            assert!(bad.history.invalid_motion);
            assert_eq!(history.advance(bad.history), Some(Discontinuity::Motion));
            assert_eq!(history.advance(good.history), Some(Discontinuity::Motion));
            assert_eq!(history.advance(good.history), None);
        }
    }

    #[test]
    fn disabled_guard_keeps_finite_inputs_and_legacy_nonfinite_resets() {
        let mut history = Motion::evaluate([1.0; 2], [0.0; 2], None, false).history;
        let sample = Motion::evaluate([-1.0; 2], [2.0, -1.25], None, false);
        assert_eq!(sample.jitter, [2.0, -1.25]);
        assert_eq!(history.advance(sample.history), None);
        let invalid = Motion::evaluate([f32::INFINITY, -1.0], sample.jitter, None, false);
        assert_eq!(invalid.scale, [1.0, -1.0]);
        assert_eq!(
            history.advance(invalid.history),
            Some(Discontinuity::Motion)
        );
    }

    #[test]
    fn history_only_reuses_consecutive_successes() {
        assert!(needs_reset(0, 1, false));
        assert!(needs_reset(0, 7, false));
        assert!(needs_reset(3, 5, false));
        assert!(needs_reset(3, 4, true));
        assert!(!needs_reset(3, 4, false));
    }

    #[test]
    fn a_cut_resets_once_and_bad_motion_cannot_seed_the_next_frame() {
        let mut h = History::default();
        let mut reset = |axes, invalid_motion| {
            h.advance(History {
                axes,
                invalid_motion,
                ..History::default()
            })
            .is_some()
        };
        let mut pose = [[0.0; 3]; 4];
        pose[2][2] = 1.0;
        assert!(!reset(Some(pose), false));
        pose[3][0] = 1.5;
        assert!(!reset(Some(pose), false));
        pose[3][0] = 90.0;
        assert!(reset(Some(pose), false));
        assert!(!reset(Some(pose), false));
        assert!(reset(None, true));
        pose[3][0] = 0.0;
        assert!(reset(Some(pose), false));
        assert!(!reset(Some(pose), false));
        assert!(!reset(None, false));
        pose[3][0] = 120.0;
        assert!(!reset(Some(pose), false));
    }

    #[test]
    fn distinguish_camera_motion_from_a_cut() {
        let mut a = [[0.0; 3]; 4];
        a[2][2] = 1.0;
        let mut b = a;
        b[3][0] = 2.0;
        assert!(!cut(a, b));
        b[3][0] = 100.0;
        assert!(cut(a, b));
        b = a;
        b[2][2] = -1.0;
        assert!(cut(a, b));
    }

    #[test]
    fn scale_requires_sustained_gpu_pressure_and_recovers_slowly() {
        let mut s = Scale::default();
        let sample = |frame_ms, busy_percent, prep_ms, gpu_wait_ms| Load {
            frame_ms,
            busy_percent,
            prep_ms,
            gpu_wait_ms,
        };
        for _ in 0..30 {
            assert!(!s.update(11.1, sample(16.0, 99.0, 15.0, 1.0)));
            assert!(!s.update(11.1, sample(16.0, 65.0, 5.0, 0.0)));
        }
        for _ in 0..3 {
            assert!(!s.update(11.1, sample(16.0, 98.0, 5.0, 1.0)));
        }
        s.interrupted();
        for i in 1..=4 {
            assert_eq!(s.update(11.1, sample(16.0, 98.0, 5.0, 1.0)), i == 4);
        }
        assert_eq!(s.steps, 1);
        for i in 1..=20 {
            assert_eq!(s.update(11.1, sample(11.1, 60.0, 5.0, 0.0)), i == 20);
        }
        assert_eq!(s.steps, 0);
    }
}
