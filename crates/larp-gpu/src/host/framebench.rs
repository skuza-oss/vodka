use crate::overlay::perf::frame_lows;

#[derive(Default)]
pub(super) struct Window {
    warmup_us: u64,
    elapsed_us: u64,
    token: u64,
    repeated_us: u64,
    repeats: u64,
    times: Vec<u32>,
}

impl Window {
    pub(super) fn start(token: u64) -> Self {
        Self {
            warmup_us: 15_000_000,
            token,
            times: Vec::with_capacity(12_000),
            ..Self::default()
        }
    }

    pub(super) fn frame(&mut self, token: u64, us: u32) {
        if self.warmup_us > 0 {
            self.token = token;
            self.warmup_us = self.warmup_us.saturating_sub(u64::from(us));
            if self.warmup_us == 0 {
                tracing::info!("frame budget: starting 120 second windows");
            }
            return;
        }
        // A replay has no new origin event. Charge its time to the next
        // distinct title frame so replaying a stalled picture cannot raise FPS.
        self.elapsed_us += u64::from(us);
        if token == self.token {
            self.repeated_us += u64::from(us);
            self.repeats += 1;
        } else {
            self.token = token;
            let interval = u64::from(us) + std::mem::take(&mut self.repeated_us);
            self.times.push(interval.min(u64::from(u32::MAX)) as u32);
        }
        if self.elapsed_us < 120_000_000 {
            return;
        }
        let frames = self.times.len();
        let elapsed_us = std::mem::take(&mut self.elapsed_us);
        let repeats = std::mem::take(&mut self.repeats);
        let fps = frames as f64 * 1e6 / elapsed_us as f64;
        let pending_us = std::mem::take(&mut self.repeated_us);
        let longest_us = u64::from(self.times.iter().copied().max().unwrap_or(0)).max(pending_us);
        if let Some(stats) = stats(&mut self.times) {
            tracing::info!(
                frames,
                repeats,
                pending_us,
                seconds = elapsed_us as f64 / 1e6,
                fps,
                low_1_fps = stats.low_1,
                low_01_fps = stats.low_01,
                p99_ms = stats.p99_ms,
                longest_ms = longest_us as f64 / 1e3,
                over_90hz_budget = stats.over_budget,
                over_12_5_ms = stats.slow,
                over_two_ticks_90hz = stats.hitches,
                "frame budget: title present intervals"
            );
        } else {
            tracing::warn!(
                frames,
                fps,
                repeats,
                longest_ms = longest_us as f64 / 1e3,
                elapsed_us,
                "frame budget: too few presents for 1% lows"
            );
        }
        self.times.clear();
    }
}

struct Stats {
    low_1: f32,
    low_01: f32,
    p99_ms: f64,
    over_budget: usize,
    slow: usize,
    hitches: usize,
}

fn stats(times: &mut [u32]) -> Option<Stats> {
    let [one, tenth, _] = frame_lows(times.iter().map(|&us| us as f32 / 1000.0))?;
    let rank = (times.len() * 99).div_ceil(100);
    let p99 = *times.select_nth_unstable(rank - 1).1;
    Some(Stats {
        low_1: 1000.0 / one,
        low_01: 1000.0 / tenth,
        p99_ms: f64::from(p99) / 1000.0,
        over_budget: times.iter().filter(|&&us| us > 11_111).count(),
        slow: times.iter().filter(|&&us| us > 12_500).count(),
        hitches: times.iter().filter(|&&us| us > 22_222).count(),
    })
}

#[test]
fn replays_count_toward_elapsed_time_but_do_not_create_frames() {
    let mut window = Window::start(1);
    window.frame(2, 15_000_000);
    window.frame(2, 90_000);
    window.frame(3, 10_000);
    assert_eq!(window.times, [100_000]);
    assert_eq!(window.repeats, 1);
    window.frame(3, 119_900_000);
    assert_eq!(window.elapsed_us, 0);
    window.frame(4, 30_000);
    assert_eq!(window.times, [30_000]);
}

#[test]
fn a_single_hitch_changes_the_lows_even_when_p99_is_unchanged() {
    let mut times = [11_111; 1000];
    times[10] = 12_500;
    times[..10].fill(22_222);
    times[0] = 50_000;
    let s = stats(&mut times).unwrap();
    assert_eq!(s.p99_ms, 12.5);
    assert_eq!(s.over_budget, 11);
    assert!((s.low_1 - 40.0).abs() < 0.001);
    assert_eq!(s.low_01, 20.0);
    assert_eq!((s.slow, s.hitches), (10, 1));
}
