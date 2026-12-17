//! Rank startup candidates and high-coverage depth families, then use the
//! progress tick to submit at most one registered graphics PSO when idle.
use super::super::{
    created::Listed,
    forecast,
    rolling::{Model, Submission},
};
use super::*;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

// Reserve the original selection slots. Both groups still share the
// speculative worker queue, behind draw requests and historical preloads.
const FAMILY_LIMIT: usize = 2 * SIBLING_LIMIT;

type Observation = ([u8; 32], bool);

struct Live {
    tx: SyncSender<Observation>,
    dropped: AtomicU64,
    state: Mutex<State>,
}

type Registry = Mutex<Option<HashMap<String, Arc<Pending>>>>;

struct State {
    rx: Receiver<Observation>,
    model: Model,
    outstanding: HashSet<String>,
    reconciled: (u64, u64),
    reclaimed: usize,
    last_frame: u64,
    issued: usize,
    ready: usize,
    late: usize,
}

static LIVE: OnceLock<Live> = OnceLock::new();
static STARTED: AtomicBool = AtomicBool::new(false);

pub(super) fn select(
    list: &[Listed],
    drawn: &HashSet<String>,
    quads: &HashSet<String>,
) -> HashSet<String> {
    let records: Vec<_> = list
        .iter()
        .map(|r| forecast::Record {
            key: r.key(),
            state: r.state_id(),
            stages: &r.shaders,
        })
        .collect();
    let known: HashSet<_> = records
        .iter()
        .filter(|r| drawn_history(&r.key, drawn, quads).0)
        .map(|r| r.key.clone())
        .collect();
    if known.is_empty() {
        return HashSet::new();
    }
    let mut ranked = forecast::rank(&records, &known, SIBLING_LIMIT);
    let mut shadows = 0;
    let mut families = 0;
    let mut planned = HashSet::new();
    if let Some(lengths) = super::super::created::forecast_lengths() {
        let mut zero = HashMap::new();
        for r in list {
            if r.shaders.iter().any(|s| s.0 == "mesh") {
                zero.entry(r.state_id()).or_insert_with(|| {
                    r.graphics()
                        .is_some_and(|g| g.targets.NumRenderTargets == 0)
                });
            }
        }
        shadows = forecast::reserve_shadows(&mut ranked, &records, &known, SIBLING_LIMIT, |r| {
            if !zero.get(&r.state).copied().unwrap_or(false) {
                return None;
            }
            let (_, mesh) = r.stages.iter().find(|s| s.0 == "mesh")?;
            lengths.get(mesh).copied()
        });
        planned.extend(ranked);
        families = forecast::depth_families(
            &records,
            &known,
            &mut planned,
            FAMILY_LIMIT,
            |state| zero.get(&state).copied().unwrap_or(false),
            |hash| lengths.contains_key(hash),
        );
    } else {
        planned.extend(ranked);
    }
    let mut model = Model::new(&records, &known, &planned);
    model.enable_expansion(SIBLING_LIMIT / 2);
    let (tx, rx) = sync_channel(2048);
    LIVE.get_or_init(|| Live {
        tx,
        dropped: AtomicU64::new(0),
        state: Mutex::new(State {
            rx,
            model,
            outstanding: HashSet::new(),
            reconciled: (0, 0),
            reclaimed: 0,
            last_frame: crate::frame::current(),
            issued: 0,
            ready: 0,
            late: 0,
        }),
    });
    tracing::info!(
        known = known.len(),
        selected = planned.len(),
        shadows,
        families,
        "pipelines: graphics forecast"
    );
    planned
}

pub(super) fn started() {
    STARTED.store(true, Ordering::Release);
}

// Called once per requested key. The draw thread never ranks candidates
// or waits for the progress thread. Report lost observations for reconciliation.
pub(super) fn observe(p: &Pending, ready: bool) {
    let Some(live) = LIVE.get() else { return };
    live.observe(p, ready);
}

impl Live {
    fn observe(&self, p: &Pending, ready: bool) {
        if p.base.is_none()
            && let Ok(key) = p.key.as_bytes().try_into()
            && self.tx.try_send((key, ready)).is_err()
        {
            self.dropped.fetch_add(1, Ordering::Release);
        }
    }
}

fn idle() -> bool {
    STARTED.load(Ordering::Acquire)
        && !recovering_preloads()
        && !WARMING_CACHE.load(Ordering::Relaxed)
        && !LISTING.load(Ordering::Relaxed)
        && WAITING.load(Ordering::Relaxed) == 0
        && WORKERS.load(Ordering::Relaxed) > 1
        && in_world_worker_cap() > 1
}

// In lazy mode even a selected shadow must be promoted to reach the queue.
// Never demote an actual draw or charge the independent cutscene allowance.
pub(super) fn promote(p: &Pending) -> bool {
    if p.computes() || p.base.is_some() {
        return false;
    }
    let tier = p.preload_tier();
    matches!(tier, TIER_NONE | TIER_NO_DEPTH_OTHER | TIER_NO_DEPTH_SHADOW)
        && p.preload_tier
            .compare_exchange(tier, TIER_PREDICTED, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
}

pub(super) fn admit(queue: &mut Queue, p: &Arc<Pending>) -> bool {
    let admitted = p.queue_state.load(Ordering::Relaxed) == NOT_QUEUED
        && p.asked.load(Ordering::Relaxed) == u64::MAX
        && !p.skip_preload()
        && p.made.get().is_none()
        && promote(p)
        && queue.push(p, QUEUED) == Some(true);
    if admitted {
        p.live_issued.store(true, Ordering::Relaxed);
    }
    admitted
}

fn submit(key: &str) -> Submission {
    let p = {
        let Ok(shared) = SHARED.try_lock() else {
            return Submission::Busy;
        };
        let Some(p) = shared.as_ref().and_then(|map| map.get(key)) else {
            return Submission::Ineligible;
        };
        p.clone()
    };
    if p.shaders.is_empty() || super::super::skipped_shader(&p.shaders).is_some() {
        return Submission::Ineligible;
    }
    // Never use the synchronous fallback in start(). Check demand again
    // under the queue lock. Workers recheck memory in should_preload_keep.
    let Ok(mut queue) = QUEUE.try_lock() else {
        return Submission::Busy;
    };
    if !idle() {
        return Submission::Busy;
    }
    if !admit(&mut queue, &p) {
        return Submission::Ineligible;
    }
    PEAK.fetch_max(
        WAITING.fetch_add(1, Ordering::Relaxed) + 1,
        Ordering::Relaxed,
    );
    Work::Any.signal().notify_one();
    Submission::Queued
}

impl State {
    fn collect(&mut self) {
        for (key, ready) in self.rx.try_iter().take(512) {
            let Ok(key) = std::str::from_utf8(&key) else {
                continue;
            };
            if self.outstanding.remove(key) {
                if ready {
                    self.ready += 1;
                } else {
                    self.late += 1;
                }
            }
            self.model
                .observe(key, self.outstanding.len() < SIBLING_LIMIT);
        }
    }

    // A first use can lose its one notification, and a worker can return a
    // prediction to NOT_QUEUED under pressure. Check at most SIBLING_LIMIT
    // keys only on these signals. Retry on contention without blocking draws.
    fn reconcile(&mut self, signals: (u64, u64), registry: &Registry) {
        if signals == self.reconciled {
            return;
        }
        let Ok(shared) = registry.try_lock() else {
            return;
        };
        let Some(map) = shared.as_ref() else { return };
        let before = self.outstanding.len();
        self.outstanding.retain(|key| {
            map.get(key).is_none_or(|p| {
                p.asked.load(Ordering::Relaxed) == u64::MAX
                    && p.queue_state.load(Ordering::Relaxed) != NOT_QUEUED
            })
        });
        // Do not guess readiness or synthesize a draw for a missing event.
        self.reclaimed += before - self.outstanding.len();
        self.reconciled = signals;
    }

    fn advance(
        &mut self,
        frame: u64,
        signals: (u64, u64),
        registry: &Registry,
        available: impl FnOnce() -> bool,
        submit: impl FnMut(&str) -> Submission,
    ) {
        self.collect();
        self.reconcile(signals, registry);
        if std::mem::replace(&mut self.last_frame, frame) == frame
            || self.outstanding.len() >= SIBLING_LIMIT
            || !self.model.has_candidates()
            || !available()
        {
            return;
        }
        if let Some(key) = self.model.submit_one(submit) {
            self.outstanding.insert(key.to_owned());
            self.issued += 1;
        }
    }
}

pub(super) fn tick() {
    let Some(live) = LIVE.get() else { return };
    let Ok(mut state) = live.state.try_lock() else {
        return;
    };
    let before = (state.issued, state.ready, state.late, state.reclaimed);
    // Pair with the release increments after recording first use or release.
    let dropped = live.dropped.load(Ordering::Acquire);
    let skipped = PREDICTIONS_SKIPPED.load(Ordering::Acquire);
    state.advance(
        crate::frame::current(),
        (dropped, skipped),
        &SHARED,
        || idle() && prediction_room(avail_memory_headroom(), crate::cardmem::fresh_figures()),
        submit,
    );
    if before != (state.issued, state.ready, state.late, state.reclaimed) {
        tracing::info!(
            issued = state.issued,
            ready = state.ready,
            late = state.late,
            outstanding = state.outstanding.len(),
            dropped,
            reclaimed = state.reclaimed,
            "pipelines: live graphics forecast"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Run alone. The cache root and live model are process-wide. Only the
    // pre-run snapshot supplies catalog entries, shader sizes and training data.
    #[test]
    #[ignore = "requires independent before and after pipeline snapshots"]
    fn compare_forecast_coverage() {
        use crate::pipeline::{blobs, created};
        use std::path::PathBuf;

        let before = PathBuf::from(std::env::var_os("FORECAST_BEFORE").expect("FORECAST_BEFORE"));
        let after = PathBuf::from(std::env::var_os("FORECAST_AFTER").expect("FORECAST_AFTER"));
        blobs::use_pipeline_cache(before.clone());
        assert!(blobs::dir() == Some(&before), "run this test alone");
        let list = created::list();
        let drawn = created::drawn();
        let quads = created::quads();
        assert!(
            !list.is_empty() && !drawn.is_empty(),
            "missing catalog or history"
        );
        let control = created::sibling_keys(&list, &drawn, SIBLING_LIMIT);
        let forecast = select(&list, &drawn, &quads);
        let later = created::snapshot_draws(&after);
        assert!(
            drawn.is_subset(&later),
            "after must extend the same history"
        );
        // Count distinct new base requests only, excluding quad-only history.
        let targets: HashSet<_> = list
            .iter()
            .filter(|r| !r.shaders.is_empty() && !r.shaders.iter().any(|s| s.0 == "compute"))
            .map(Listed::key)
            .filter(|k| later.contains(k) && !drawn_history(k, &drawn, &quads).0)
            .collect();
        assert!(
            !targets.is_empty(),
            "no new base draws in the original catalog"
        );
        println!("new catalogued base draws = {}", targets.len());
        assert!(control.len() <= SIBLING_LIMIT);
        assert!(forecast.len() <= SIBLING_LIMIT + FAMILY_LIMIT);
        for (name, picks) in [("siblings", control), ("forecast", forecast)] {
            println!(
                "{name} selected {} and matched {}",
                picks.len(),
                picks.intersection(&targets).count()
            );
        }
    }

    // Four pairs establish a transition. A draw in a fifth family leaves
    // an eligible candidate in the model even while the live budget is full.
    fn saturated() -> (SyncSender<Observation>, State) {
        let stages = (0..5)
            .map(|i| [("mesh", i.to_string())])
            .collect::<Vec<_>>();
        let records = stages
            .iter()
            .enumerate()
            .flat_map(|(i, stages)| {
                [1, 2].map(move |state| forecast::Record {
                    key: format!("{i}{state}"),
                    state,
                    stages,
                })
            })
            .collect::<Vec<_>>();
        let prior = records[..8].iter().map(|r| r.key.clone()).collect();
        let mut model = Model::new(&records, &prior, &HashSet::new());
        model.observe("41", true);
        assert!(model.has_candidates());
        let (tx, rx) = sync_channel(1);
        let outstanding = (0..SIBLING_LIMIT).map(|i| format!("{i:032x}")).collect();
        (
            tx,
            State {
                model,
                rx,
                outstanding,
                last_frame: 0,
                reconciled: (0, 0),
                issued: SIBLING_LIMIT,
                ready: 0,
                late: 0,
                reclaimed: 0,
            },
        )
    }

    #[test]
    fn full_budget_stops_submission_until_first_use_and_rechecks_idle() {
        let (tx, mut state) = saturated();
        let registry = Mutex::new(None);
        let unexpected = |_: &str| panic!("submitted without a free slot, frame, or idle worker");
        state.advance(1, (0, 0), &registry, || true, unexpected);
        tx.try_send(([b'0'; 32], true)).unwrap();
        state.advance(1, (0, 0), &registry, || true, unexpected);
        assert_eq!(state.ready, 1);
        state.advance(2, (0, 0), &registry, || false, unexpected);
        state.advance(3, (0, 0), &registry, || true, |_| Submission::Busy);
        state.advance(
            4,
            (0, 0),
            &registry,
            || true,
            |key| {
                assert_eq!(key, "42");
                Submission::Queued
            },
        );
        assert_eq!(state.issued, SIBLING_LIMIT + 1);
        assert_eq!(state.outstanding.len(), SIBLING_LIMIT);
        assert!(state.outstanding.contains("42"));
    }

    #[test]
    fn lost_first_use_recovers_after_contention_without_counting_a_hit() {
        let (tx, state) = saturated();
        let live = Live {
            tx,
            state: Mutex::new(state),
            dropped: AtomicU64::new(0),
        };
        let mut requested = Pending::new(Vec::new(), None);
        requested.key = "0".repeat(32);
        requested.queue_state.store(MAKING, Ordering::Relaxed);
        requested.asked.store(1, Ordering::Relaxed);
        live.tx.try_send(([b'x'; 32], false)).unwrap();
        live.observe(&requested, true);
        let dropped = live.dropped.load(Ordering::Acquire);
        assert_eq!(dropped, 1);
        let mut state = live.state.lock().unwrap();
        let registry = Mutex::new(Some(HashMap::from([(
            requested.key.clone(),
            Arc::new(requested),
        )])));
        let guard = registry.lock().unwrap();
        state.advance(1, (dropped, 0), &registry, || true, |_| panic!("full"));
        drop(guard);
        state.advance(2, (dropped, 0), &registry, || true, |_| Submission::Queued);
        assert_eq!((state.reclaimed, state.ready, state.late), (1, 0, 0));
        assert!(state.outstanding.contains("42"));
        assert_eq!(state.outstanding.len(), SIBLING_LIMIT);
        live.tx.try_send(([b'0'; 32], false)).unwrap();
        state.advance(3, (1, 0), &registry, || true, |_| panic!("duplicate"));
        assert_eq!((state.reclaimed, state.ready, state.late), (1, 0, 0));
    }

    #[test]
    fn worker_release_frees_a_slot_but_completed_unused_work_stays_charged() {
        let (_tx, mut state) = saturated();
        let kept = Arc::new(Pending::new(Vec::new(), None));
        kept.queue_state.store(MAKING, Ordering::Relaxed);
        assert!(kept.made.set(None).is_ok());
        let released = Arc::new(Pending::new(Vec::new(), None));
        released.queue_state.store(MAKING, Ordering::Relaxed);
        let skipped = AtomicU64::new(0);
        assert!(released.refuse_prediction(&skipped));
        let registry = Mutex::new(Some(HashMap::from([
            ("0".repeat(32), kept),
            (format!("{:032x}", 1), released),
        ])));
        state.advance(
            1,
            (0, skipped.load(Ordering::Acquire)),
            &registry,
            || false,
            |_| panic!("not idle"),
        );
        assert!(state.outstanding.contains(&"0".repeat(32)));
        assert_eq!(state.outstanding.len(), SIBLING_LIMIT - 1);
        assert_eq!(state.reclaimed, 1);
    }

    #[test]
    fn only_the_matching_first_request_returns_a_slot() {
        let (tx, rx) = sync_channel(4);
        let mut state = State {
            rx,
            model: Model::new(&[], &HashSet::new(), &HashSet::new()),
            outstanding: ["a".repeat(32), "b".repeat(32)].into(),
            reconciled: (0, 0),
            reclaimed: 0,
            last_frame: 0,
            issued: 2,
            ready: 0,
            late: 0,
        };
        for k in [b'c', b'a', b'a'] {
            tx.try_send(([k; 32], true)).unwrap();
        }
        state.collect();
        assert_eq!(state.outstanding, HashSet::from(["b".repeat(32)]));
        assert_eq!(state.ready, 1);
        tx.try_send(([b'b'; 32], false)).unwrap();
        state.collect();
        assert_eq!(state.late, 1);
        assert!(state.outstanding.is_empty());
    }
}
