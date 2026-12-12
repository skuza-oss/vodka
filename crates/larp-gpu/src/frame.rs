//! Frame pacing: the title sets a frame interval and waits for each frame
//! to begin. Ours is a clock started by the first interval set, ticking
//! once per interval; the token is the frame number. Each event kind
//! (origin, vblank, flip) happens once per tick, so two waits for the same
//! kind never end on the same tick: the title polls the origin
//! with "token on time-out" (starting its next frame at once) and is paced
//! by a blocking wait for the flip before each present.
//!
//! shortcut: event offsets are ignored (every event is at the tick); tie
//! the clock to presentation if a title paces by them.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::object::{HRESULT, S_FALSE, S_OK, This};

/// What a wait returns when its time is up first.
const TIMEOUT: HRESULT = S_FALSE;
/// The frame-origin event: the one that starts frames and makes tokens.
const ORIGIN: u32 = 0;
/// Make the frame's token even if the wait times out (the title starts the
/// frame early).
const TOKEN_ON_TIMEOUT: u32 = 2;
const SIXTIETH: Duration = Duration::from_micros(16_667);
/// Final spin-wait margin before a frame-wait deadline (`1.5 ms`), absorbing
/// Windows `sleep()` timer overshoot (~0.5–1.5 ms) for smooth 30/40/60 FPS cap
/// frame pacing.
const SPIN_MARGIN: Duration = Duration::from_micros(1500);

/// Splits a wait duration into `(coarse_sleep, spin_tail)`: sleeps up to
/// [`SPIN_MARGIN`] before the deadline and spins the remaining tail.
fn sleep_spin_split(wait: Duration) -> (Duration, Duration) {
    if wait.is_zero() {
        return (Duration::ZERO, Duration::ZERO);
    }
    if wait > SPIN_MARGIN {
        (wait - SPIN_MARGIN, SPIN_MARGIN)
    } else {
        (Duration::ZERO, wait)
    }
}

/// Hybrid sleep + `SPIN_MARGIN` spin tail wait; returns immediately when
/// `wait` is zero.
fn sleep_then_spin(wait: Duration) {
    if wait.is_zero() {
        return;
    }
    let Some(deadline) = Instant::now().checked_add(wait) else {
        return;
    };
    let (coarse, _) = sleep_spin_split(wait);
    if !coarse.is_zero() {
        std::thread::sleep(coarse);
    }
    while Instant::now() < deadline {
        std::hint::spin_loop();
    }
}

struct Clock {
    start: Instant,
    interval: Duration,
    /// The tick number at `start` (ticks go on across interval changes).
    first: u64,
}

static CLOCK: Mutex<Option<Clock>> = Mutex::new(None);
static FRAME: AtomicU64 = AtomicU64::new(0);
/// Live `frame_rate` override from F10 (`larp_hle::settings::asking`, issue #219):
/// `(interval_us, until_frame)`. When the title commits a live `frame_rate` change,
/// its `frame_settings_apply_display_q` reads the previous value and calls
/// `SetFrameIntervalX` with the stale interval right before committing the new
/// block. Applying the new interval immediately and correcting any stale
/// `SetFrameIntervalX` during that commit window eliminates the 1-change lag.
static LIVE_OVERRIDE_US: AtomicU64 = AtomicU64::new(0);
static LIVE_OVERRIDE_UNTIL: AtomicU64 = AtomicU64::new(0);

/// The frame-rate cap the settings resolved for this run: `u32::MAX` for the
/// title's own interval (the default), 0 for unlimited, else frames a second.
/// Set by the settings layer before the title runs and at every live change.
static CAP: AtomicU32 = AtomicU32::new(u32::MAX);

/// The cap now, `None` while the title's own interval is in charge.
fn cap() -> Option<u32> {
    match CAP.load(Ordering::Relaxed) {
        u32::MAX => None,
        fps => Some(fps),
    }
}

/// Tells the clock the cap the settings layer resolved (the settings file,
/// `LARP_FRAME_RATE` or the menu): `None` leaves the title's own interval in
/// charge, `Some(0)` is unlimited and a number is a cap in frames a second.
pub fn set_cap(cap: Option<u32>) {
    CAP.store(cap.unwrap_or(u32::MAX), Ordering::Relaxed);
}

/// The interval the clock ticks at for the title's `length` request (0 is
/// its 60 Hz default) under `cap`: unlimited is a zero interval that never
/// waits, above 60 ours replaces the title's request (1 s / cap, in whole
/// nanoseconds), and unset or 1..=60 leave the title's own interval exactly
/// as it was.
fn interval_for(length: u32, cap: Option<u32>) -> Duration {
    match cap {
        Some(0) => Duration::ZERO,
        Some(fps) if fps > 60 => Duration::from_nanos(1_000_000_000 / u64::from(fps)),
        _ => match length {
            0 => SIXTIETH,
            us => Duration::from_micros(u64::from(us)),
        },
    }
}

/// Applies a live `frame_rate` cap from the layer's F10 settings menu immediately
/// and shields the clock against the title's stale `SetFrameIntervalX` calls
/// emitted during the same settings commit (#219). `Some(0)` is the menu's
/// unlimited choice: the clock does not wait at all. A 20..60 value keeps the
/// timing this file had before the cap: the clock is left where it is and the
/// title's own `SetFrameIntervalX` follows, while leaving a cap of ours
/// (unlimited, or above 60) puts the clock back on the title's interval at
/// once.
pub fn apply_live_fps(fps: Option<u32>) {
    let before = cap();
    set_cap(fps);
    let Some(fps) = fps.filter(|&f| f > 0) else {
        LIVE_OVERRIDE_US.store(0, Ordering::Relaxed);
        LIVE_OVERRIDE_UNTIL.store(0, Ordering::Relaxed);
        // Unlimited: no wait. The title's own setting again: only a clock
        // ours was pacing (no cap or above 60 before this call) returns to
        // the title's interval here; a 20..60 value leaves the clock
        // untouched, as it did before the cap existed.
        if matches!(fps, Some(0)) || matches!(before, Some(0) | Some(61..)) {
            let interval = interval_for(0, cap());
            tracing::info!(?interval, ?fps, "frame interval: applied live frame_rate setting");
            set_clock_interval(interval);
        }
        return;
    };
    let us = (1_000_000u64 + u64::from(fps) / 2) / u64::from(fps);
    let until = FRAME.load(Ordering::Relaxed).saturating_add(4);
    LIVE_OVERRIDE_US.store(us, Ordering::Relaxed);
    LIVE_OVERRIDE_UNTIL.store(until, Ordering::Release);
    let interval = Duration::from_micros(us);
    tracing::info!(fps, ?interval, "frame interval: applied live frame_rate setting");
    set_clock_interval(interval);
}

fn set_clock_interval(interval: Duration) {
    // A new interval starts from now, after the last tick handed out.
    let first = LAST
        .iter()
        .map(|t| t.load(Ordering::Relaxed))
        .max()
        .unwrap_or(0);
    *clock() = Some(Clock {
        start: Instant::now(),
        interval,
        first,
    });
}

fn effective_interval_us(asked_us: u32) -> Duration {
    let override_us = LIVE_OVERRIDE_US.load(Ordering::Relaxed);
    if override_us != 0 && FRAME.load(Ordering::Relaxed) <= LIVE_OVERRIDE_UNTIL.load(Ordering::Acquire) {
        return Duration::from_micros(override_us);
    }
    if override_us != 0 {
        LIVE_OVERRIDE_US.store(0, Ordering::Relaxed);
    }
    interval_for(asked_us, cap())
}

fn clock() -> std::sync::MutexGuard<'static, Option<Clock>> {
    CLOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Device method: a frame every `length` microseconds. The period is how
/// many intervals a frame may take to reach the display (pipeline depth),
/// not part of the rate.
pub(crate) extern "system" fn set_interval(
    _: This,
    _output: This,
    length: u32,
    _period: u32,
    _flags: u32,
) -> HRESULT {
    let interval = effective_interval_us(length);
    tracing::info!(?interval, asked_us = length, "frame interval: asked by the title");
    set_clock_interval(interval);
    S_OK
}

/// The clock's interval now (a sixtieth before the title set one).
fn clock_interval() -> Duration {
    clock().as_ref().map_or(SIXTIETH, |c| c.interval)
}

/// Device method: events are scheduled at every tick.
pub(crate) extern "system" fn schedule(
    _: This,
    _kind: u32,
    _offset: u32,
    _list: *const u8,
    _flags: u32,
) -> HRESULT {
    S_OK
}

/// Frames begun so far (frame waits that ended).
pub fn current() -> u64 {
    FRAME.load(Ordering::Relaxed)
}

/// Per event kind (origin, vblank, flip and later kinds): the last tick a
/// wait for it ended on.
static LAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn last(kind: u32) -> &'static AtomicU64 {
    &LAST[(kind as usize).min(LAST.len() - 1)]
}

/// The next tick after `last` a wait for its kind ended on, and how long
/// until it: an event happens once per tick, so a wait woken a little early
/// must not let the next one end on the same tick.
fn next_tick_in(c: &Clock, last: u64) -> (u64, Duration) {
    if c.interval.is_zero() {
        // Unlimited: every wait ends at once, on a tick of its own.
        return (last + 1, Duration::ZERO);
    }
    let elapsed = c.start.elapsed().as_nanos();
    let interval = c.interval.as_nanos().max(1);
    let tick = (c.first + (elapsed / interval + 1) as u64).max(last + 1);
    let at = u128::from(tick - c.first) * interval;
    (
        tick,
        Duration::from_nanos(at.saturating_sub(elapsed) as u64),
    )
}

/// The next tick after now and after the last one a wait for `kind` ended
/// on, and how long until it. The clock made before the title's first
/// `SetFrameIntervalX` starts from the cap.
fn next_tick(kind: u32) -> (u64, Duration) {
    let mut clock = clock();
    let c = clock.get_or_insert_with(|| Clock {
        start: Instant::now(),
        interval: interval_for(0, cap()),
        first: 0,
    });
    next_tick_in(c, last(kind).load(Ordering::Relaxed))
}

/// Device method: blocks until the next tick (or the time-out); an origin
/// wait then hands out the new frame's token. Other events keep the token
/// the title passes. Ticks are absolute (start plus whole intervals), so
/// lateness never accumulates.
pub(crate) extern "system" fn wait(
    _: This,
    kind: u32,
    timeout_ms: u32,
    _list: *const u8,
    flags: u32,
    token: *mut u64,
) -> HRESULT {
    larp_tracy::title_thread_name("title: waits for frame events");
    let _zones = crate::submitzones::enter(crate::submitzones::Place::FrameWait);
    let origin = kind == ORIGIN;
    let (mut tick, mut wait) = next_tick(kind);
    let limit = Duration::from_millis(u64::from(timeout_ms));
    // A poll: its time is up before the clock's next tick can come.
    let _timed = crate::framewaits::call(if limit < clock_interval() {
        crate::framewaits::Call::EventPoll
    } else {
        crate::framewaits::Call::EventWait
    });
    // A blocking wait for an event that has happened since the last wait
    // for it ended (a frame took longer than a tick) ends at once, on the
    // tick that passed: sleeping on to the next one cost 17 ms of every
    // 730 ms frame (one run: "2.0 frame waits sleeping 16.8 ms"). Polls (a
    // time-out shorter than a tick) answer as before.
    if limit >= wait
        && tick > last(kind).load(Ordering::Relaxed) + 1
    {
        tick -= 1;
        wait = Duration::ZERO;
    }
    let wait_us = wait.min(limit).as_micros() as u64;
    crate::framewaits::slept(wait_us);
    crate::host::note_hitch_us(crate::host::HITCH_FRAME_WAIT, wait_us);
    let hr = if wait > limit {
        sleep_then_spin(limit);
        TIMEOUT
    } else {
        sleep_then_spin(wait);
        last(kind).fetch_max(tick, Ordering::Relaxed);
        S_OK
    };
    #[cfg(feature = "diagnostics")]
    {
        use crate::copystat::{C, add};
        add(C::PaceWaits, 1);
        add(C::PaceUs, wait.min(limit).as_micros() as u64);
    }
    // A frame begun on a time-out takes no tick: its flip still does.
    if origin && (hr == S_OK || flags & TOKEN_ON_TIMEOUT != 0) {
        // Tokens count frames (consecutive), not ticks.
        let frame = FRAME.fetch_add(1, Ordering::Relaxed) + 1;
        // The title's frame as it begins one: the origin event's new token.
        larp_tracy::frame_mark_named!("title frame (origin event)");
        crate::host::tick();
        crate::cardmem::pressure_tick(frame);
        crate::stall::start();
        crate::reflex::submit_begin();
        if !token.is_null() {
            // SAFETY: checked non-null; the title passes its token.
            unsafe { token.write(frame) };
        }
    }
    #[cfg(feature = "diagnostics")]
    tracing::trace!(
        kind,
        timeout_ms,
        flags,
        hr,
        tick,
        wait_us = wait.as_micros() as u64,
        frame = current(),
        "frame wait: returned"
    );
    hr
}

/// Device method: no statistics are kept, so none are returned.
pub(crate) extern "system" fn statistics(
    _: This,
    _token: u64,
    _kinds: u32,
    count: *mut u32,
    _out: *mut u8,
) -> HRESULT {
    if !count.is_null() {
        // SAFETY: checked non-null.
        unsafe { count.write(0) };
    }
    S_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests below drive the process-wide clock, cap and #219 state: one
    /// at a time.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn sleep_spin_split_keeps_zero_overhead_and_caps_spin_tail_at_1500us() {
        assert_eq!(sleep_spin_split(Duration::ZERO), (Duration::ZERO, Duration::ZERO));
        assert_eq!(
            sleep_spin_split(Duration::from_micros(500)),
            (Duration::ZERO, Duration::from_micros(500))
        );
        assert_eq!(
            sleep_spin_split(Duration::from_micros(1500)),
            (Duration::ZERO, Duration::from_micros(1500))
        );
        assert_eq!(
            sleep_spin_split(Duration::from_micros(1501)),
            (Duration::from_micros(1), Duration::from_micros(1500))
        );
        assert_eq!(
            sleep_spin_split(SIXTIETH),
            (Duration::from_micros(16_667 - 1500), Duration::from_micros(1500))
        );

        let t0 = Instant::now();
        sleep_then_spin(Duration::ZERO);
        assert!(t0.elapsed() < Duration::from_millis(5));

        sleep_then_spin(Duration::MAX);
    }

    #[test]
    fn live_fps_override_absorbs_stale_title_set_interval_during_commit() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let saved_frame = FRAME.load(Ordering::Relaxed);
        FRAME.store(100, Ordering::Relaxed);

        // Live 30 -> 60 change: stale 33.333ms from the title during commit is overridden to 16.667ms.
        apply_live_fps(Some(60));
        assert_eq!(effective_interval_us(33_333), Duration::from_micros(16_667));
        // Live 60 -> 30 change: stale 16.667ms is overridden to 33.333ms.
        apply_live_fps(Some(30));
        assert_eq!(effective_interval_us(16_667), Duration::from_micros(33_333));
        // Once the commit window passes, the title's own SetFrameIntervalX takes effect normally.
        FRAME.store(105, Ordering::Relaxed);
        assert_eq!(effective_interval_us(25_000), Duration::from_micros(25_000));

        apply_live_fps(None);
        FRAME.store(saved_frame, Ordering::Relaxed);
    }

    #[test]
    fn the_cap_decides_the_interval_and_unlimited_never_waits() {
        // Unset: the title's request, with its 0 meaning a sixtieth.
        assert_eq!(interval_for(0, None), SIXTIETH);
        assert_eq!(interval_for(16_667, None), Duration::from_micros(16_667));
        // The menu's 20/30/40/60 stay the title's own request.
        for cap in [20, 30, 40, 60] {
            assert_eq!(interval_for(0, Some(cap)), SIXTIETH, "cap {cap}");
            assert_eq!(
                interval_for(25_000, Some(cap)),
                Duration::from_micros(25_000),
                "cap {cap}"
            );
        }
        // Unlimited: no wait, whatever the title asks for.
        assert_eq!(interval_for(0, Some(0)), Duration::ZERO);
        assert_eq!(interval_for(16_667, Some(0)), Duration::ZERO);
        // Above 60: ours replaces the title's, in whole nanoseconds.
        assert_eq!(interval_for(0, Some(61)), Duration::from_nanos(16_393_442));
        assert_eq!(
            interval_for(16_667, Some(120)),
            Duration::from_nanos(8_333_333)
        );
        assert_eq!(
            interval_for(33_333, Some(240)),
            Duration::from_nanos(4_166_666)
        );
    }

    #[test]
    fn a_zero_interval_never_waits() {
        // A clock of the test's own: the slowest thing this test could do is
        // fail, and it never writes the process-wide clock().
        let zero = Clock {
            start: Instant::now(),
            interval: Duration::ZERO,
            first: 0,
        };
        let (tick, wait) = next_tick_in(&zero, 7);
        assert_eq!(wait, Duration::ZERO, "a zero interval slept");
        assert_eq!(tick, 8, "a zero-interval tick follows the last one");
        // The same clock with an interval does wait, and says for how long.
        let timed = Clock {
            start: Instant::now(),
            interval: Duration::from_nanos(8_333_333),
            first: 0,
        };
        let (_, wait) = next_tick_in(&timed, 0);
        assert!(wait <= Duration::from_nanos(8_333_333));
    }

    #[test]
    fn live_changes_move_the_clock_and_shield_only_capped_values() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let saved_frame = FRAME.load(Ordering::Relaxed);
        let saved_cap = CAP.load(Ordering::Relaxed);
        FRAME.store(100, Ordering::Relaxed);

        // 60: a capped value, the #219 shield, the clock at 16.667 ms.
        apply_live_fps(Some(60));
        assert_eq!(cap(), Some(60));
        assert_eq!(clock_interval(), Duration::from_micros(16_667));
        assert_ne!(LIVE_OVERRIDE_US.load(Ordering::Relaxed), 0, "the #219 shield is missing at 60");

        // Unlimited: no wait, and nothing shielded.
        apply_live_fps(Some(0));
        assert_eq!(cap(), Some(0));
        assert_eq!(clock_interval(), Duration::ZERO);
        assert_eq!(LIVE_OVERRIDE_US.load(Ordering::Relaxed), 0, "the #219 shield is still set at unlimited");
        assert_eq!(effective_interval_us(16_667), Duration::ZERO);

        // Back to 60: the clock returns at once.
        apply_live_fps(Some(60));
        assert_eq!(cap(), Some(60));
        assert_eq!(clock_interval(), Duration::from_micros(16_667));

        // The title's own setting again after a 20..60 value keeps the timing
        // this file had before the cap: the clock is not touched.
        apply_live_fps(None);
        assert_eq!(cap(), None);
        assert_eq!(
            clock_interval(),
            Duration::from_micros(16_667),
            "a 20..60 value must not move the clock"
        );
        assert_eq!(effective_interval_us(25_000), Duration::from_micros(25_000));

        // 30 -> the title's own: untouched too.
        apply_live_fps(Some(30));
        assert_eq!(clock_interval(), Duration::from_micros(33_333));
        apply_live_fps(None);
        assert_eq!(clock_interval(), Duration::from_micros(33_333));

        // Unlimited -> the title's own: back to a sixtieth at once.
        apply_live_fps(Some(0));
        assert_eq!(clock_interval(), Duration::ZERO);
        apply_live_fps(None);
        assert_eq!(cap(), None);
        assert_eq!(clock_interval(), SIXTIETH);

        FRAME.store(saved_frame, Ordering::Relaxed);
        CAP.store(saved_cap, Ordering::Relaxed);
    }
}
