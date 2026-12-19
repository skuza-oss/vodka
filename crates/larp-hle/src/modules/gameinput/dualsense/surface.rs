//! Ground material for surface-aware synthetic footsteps: a two-way class,
//! hard (fallback/default: tarmac, concrete, metal, wood, unknown) or soft
//! (grass, mud, dirt, sand, snow, gravel, water and cloth), probed from the
//! title's collision world.
//!
//! The weather thread polls the shape-test material hash every
//! [`PROBE_INTERVAL_MS`] while on foot in gameplay and the option is on,
//! using the same title native lock as the rain cover probe. The haptics
//! player reads the class atomically when a step fires.

use std::sync::LazyLock;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use super::live;
use super::rain::{self, EntityHandle, ProbeVec};
use super::env;

/// Hard ground: the default and fallback class.
pub(super) const HARD: u32 = 0;
/// Soft ground: grass, mud, loose terrain and other fitting surfaces.
pub(super) const SOFT: u32 = 1;

/// `SHAPETEST::START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE` impl (1.0.2.1).
const SHAPE_PROBE: usize = 0x0447_E110;
/// `GET_SHAPE_TEST_RESULT_INCLUDING_MATERIAL` impl: writes the resolved
/// material hash as its fifth argument.
const SHAPE_RESULT_MATERIAL: usize = 0x0448_3120;
/// Builds a 16-byte entity handle from a ped pointer (`(ped, out, 2)`).
const MAKE_ENTITY_HANDLE: usize = 0x002A_6520;

type ShapeProbeFn = unsafe extern "system" fn(
    start: *const ProbeVec,
    end: *const ProbeVec,
    flags: i32,
    ignore_entity: *const EntityHandle,
    mode: i32,
) -> i32;
type ShapeResultMaterialFn = unsafe extern "system" fn(
    handle: i32,
    hit: *mut i32,
    end: *mut ProbeVec,
    normal: *mut ProbeVec,
    material_hash: *mut u32,
    entity: *mut EntityHandle,
) -> u32;
type MakeEntityHandleFn = unsafe extern "system" fn(ped: usize, out: *mut EntityHandle, kind: i32);

/// Material hashes (`joaat_lower` of the manager's material name) whose
/// footsteps use the soft effect; everything else is hard.
const SOFT_MATERIALS: &[(&str, u32)] = &[
    ("DEFORM_MUD_DRY", 0xaa39_1697),
    ("DEFORM_MUD_GRASS", 0xfab5_1874),
    ("DEFORM_MUD_STICKY", 0xef03_5b2f),
    ("DEFORM_MUD_WET", 0x6afa_0a2f),
    ("DEFORM_QUICKSAND", 0xabc6_4ca4),
    ("DEFORM_SAND_DRY", 0x58f8_da94),
    ("DEFORM_SNOW", 0xf0a8_090b),
    ("DISPLAY_FEATHER", 0x388e_0e13),
    ("INT_CLOTH", 0x781c_4292),
    ("LIQ_WATER", 0x520b_f466),
    ("OBJ_FABRIC_CLOTH", 0xfe4a_8c92),
    ("PATH_DIRT_TRACK", 0x6c70_dca9),
    ("PATH_GRAVEL", 0x2e20_c734),
    ("PATH_SAND_TRACK", 0x6226_2be9),
    ("POM_MUD", 0xfc7a_6169),
    ("ROAD_GRAVEL", 0x8529_61fe),
    ("SUBMERGED_MUD", 0x2f1f_5026),
    ("TERRAIN_GRASS_GOLF", 0x9421_80d9),
    ("TERRAIN_GRASS_GOLF_FAIRWAY", 0xf35b_4a28),
    ("TERRAIN_GRASS_GOLF_GREEN", 0x1b38_bfb0),
    ("TERRAIN_GRASS_MINI_GOLF", 0xd685_8387),
    ("TERRAIN_MUD_HARD", 0x7fe2_6a77),
    ("TERRAIN_MUD_SOFT", 0x5f53_fafd),
    ("TERRAIN_MULCH_ORANGE", 0x2372_30e5),
    ("TERRAIN_SNOW_COMPACT", 0xf728_8f7c),
    ("TRACK_SAND_LOOSE", 0xff74_82a1),
];

/// Whether `material_hash` belongs to the soft ground class.
pub(super) fn is_soft_material(material_hash: u32) -> bool {
    material_hash != 0 && SOFT_MATERIALS.iter().any(|&(_, hash)| hash == material_hash)
}

/// `LARP_DS_STEP_SURFACE`: material-aware footsteps on/off (default on).
pub(super) fn enabled() -> bool {
    if let Some(v) = live::flag("LARP_DS_STEP_SURFACE") { return v; }
    static ENABLED: LazyLock<bool> = LazyLock::new(|| match std::env::var("LARP_DS_STEP_SURFACE") {
        Ok(raw) => !env::off(&raw),
        Err(_) => true,
    });
    *ENABLED
}

static SURFACE_CLASS: AtomicU32 = AtomicU32::new(HARD);

/// Whether the last ground probe was a soft material (false = hard/default).
pub(super) fn is_soft() -> bool {
    SURFACE_CLASS.load(Ordering::Relaxed) == SOFT
}

fn set_hard() {
    SURFACE_CLASS.store(HARD, Ordering::Relaxed);
}

/// How often the downward ground probe runs.
const PROBE_INTERVAL_MS: u64 = 250;

struct SurfaceState {
    handle: i32,
    submitted_ms: u64,
    next_probe_ms: u64,
    last_hash: u32,
    logged: bool,
    failed_logged: bool,
}

static STATE: Mutex<SurfaceState> = Mutex::new(SurfaceState {
    handle: 0,
    submitted_ms: 0,
    next_probe_ms: 0,
    last_hash: 0,
    logged: false,
    failed_logged: false,
});

/// Updates the stored class from a probe's material hash (0: no/unusable hit
/// -> hard fallback) and logs the first result and class changes.
fn apply_material(state: &mut SurfaceState, material_hash: u32) {
    let soft = is_soft_material(material_hash);
    let class = if soft { SOFT } else { HARD };
    let previous = SURFACE_CLASS.swap(class, Ordering::Relaxed);
    if !state.logged || previous != class {
        state.logged = true;
        tracing::info!(
            material = format_args!("{material_hash:#010x}"),
            soft,
            "footsteps: ground surface"
        );
    } else if state.last_hash != material_hash {
        tracing::debug!(
            material = format_args!("{material_hash:#010x}"),
            soft,
            "footsteps: ground material changed"
        );
    }
    state.last_hash = material_hash;
}

/// Submits a synchronous line probe straight down from the player, ignoring
/// the player's own ped, and returns its handle (0 if it could not be made).
fn submit_ground_probe(base: usize, ped: usize, pos: [f32; 3]) -> i32 {
    let start = ProbeVec([pos[0], pos[1], pos[2] + 0.5, 0.0]);
    let end = ProbeVec([pos[0], pos[1], pos[2] - 3.0, 0.0]);
    let mut ignore = EntityHandle([0; 2]);
    // SAFETY: the validated title functions; `start`/`end` are 16-byte
    // aligned packed Vector3s, `ignore` a 16-byte entity handle for the
    // caller-provided live local player ped.
    unsafe {
        let probe: ShapeProbeFn = std::mem::transmute(base + SHAPE_PROBE);
        let make_handle: MakeEntityHandleFn = std::mem::transmute(base + MAKE_ENTITY_HANDLE);
        rain::with_native_lock(base, || {
            make_handle(ped, &mut ignore, 2);
            probe(&start, &end, -1, &ignore, 7)
        })
    }
}

/// Polls a shape test result with material: `(status, hit, material_hash)`.
fn poll_ground_probe(base: usize, handle: i32) -> (u32, bool, u32) {
    let mut hit: i32 = 0;
    let mut end = ProbeVec([0.0; 4]);
    let mut normal = ProbeVec([0.0; 4]);
    let mut material_hash: u32 = 0;
    let mut entity = EntityHandle([0; 2]);
    // SAFETY: the validated title function; all out pointers are aligned and
    // live through the call.
    unsafe {
        let result: ShapeResultMaterialFn = std::mem::transmute(base + SHAPE_RESULT_MATERIAL);
        let status = rain::with_native_lock(base, || {
            result(handle, &mut hit, &mut end, &mut normal, &mut material_hash, &mut entity)
        });
        (status, hit != 0, material_hash)
    }
}

/// Polls the ground material under the local player while on foot in
/// gameplay, caching the hard/soft class. Called from the title's weather
/// thread (`dualsense::set_rain_haptics`, which runs every weather update).
pub(super) fn poll_from_weather_thread() {
    let base = super::base();
    if base == 0 || !super::active() || !enabled() || !crate::vehicle::on_foot_gameplay() {
        set_hard();
        let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        state.handle = 0;
        state.next_probe_ms = 0;
        return;
    }
    let now = env::now_ms();
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if state.handle != 0 {
        let (status, hit, material_hash) = poll_ground_probe(base, state.handle);
        match status {
            2 => {
                state.handle = 0;
                state.failed_logged = false;
                apply_material(&mut state, if hit { material_hash } else { 0 });
            }
            0 => {
                state.handle = 0;
                apply_material(&mut state, 0);
            }
            _ => {
                if now.saturating_sub(state.submitted_ms) > 1000 {
                    state.handle = 0;
                }
            }
        }
    }
    if state.handle == 0 && now >= state.next_probe_ms {
        let Some((ped, pos)) = rain::local_player_pose(base) else {
            apply_material(&mut state, 0);
            return;
        };
        let handle = submit_ground_probe(base, ped, pos);
        state.next_probe_ms = now.saturating_add(PROBE_INTERVAL_MS);
        if handle == 0 {
            if !state.failed_logged {
                state.failed_logged = true;
                tracing::warn!("footsteps: ground surface probe unavailable; using hard steps");
            }
            apply_material(&mut state, 0);
        } else {
            state.handle = handle;
            state.submitted_ms = now;
            let (status, hit, material_hash) = poll_ground_probe(base, handle);
            match status {
                2 => {
                    state.handle = 0;
                    state.failed_logged = false;
                    apply_material(&mut state, if hit { material_hash } else { 0 });
                }
                0 => {
                    state.handle = 0;
                    apply_material(&mut state, 0);
                }
                _ => {}
            }
        }
    }
}

/// Whether a step firing now should use the soft profile: the class is soft
/// and the surface option is on (default on; live F10 switch).
pub(super) fn step_soft_now() -> bool {
    is_soft() && enabled()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_materials_cover_natural_ground_and_hard_is_fallback() {
        for (name, hash) in [
            ("TERRAIN_MUD_SOFT", 0x5f53_fafd),
            ("TERRAIN_MUD_HARD", 0x7fe2_6a77),
            ("DEFORM_MUD_GRASS", 0xfab5_1874),
            ("TERRAIN_GRASS_GOLF", 0x9421_80d9),
            ("PATH_DIRT_TRACK", 0x6c70_dca9),
            ("TRACK_SAND_LOOSE", 0xff74_82a1),
            ("TERRAIN_SNOW_COMPACT", 0xf728_8f7c),
            ("PATH_GRAVEL", 0x2e20_c734),
            ("LIQ_WATER", 0x520b_f466),
        ] {
            assert!(is_soft_material(hash), "{name} should be soft");
        }
        for (name, hash) in [
            ("default/none", 0),
            ("DEFAULT", 0xe4df_46d5),
            ("ROAD_TARMAC", 0x03a8_480d),
            ("ROAD_CONCRETE", 0xe99f_c5c3),
            ("PATH_BRICK", 0xe70c_9c92),
            ("TERRAIN_ICE", 0x5219_cdfc),
            ("VEH_BODY_METAL", 0x88b1_a710),
            ("WOOD_SOLID_GENERIC", 0xcb91_6649),
        ] {
            assert!(!is_soft_material(hash), "{name} should be hard");
        }
    }

    #[test]
    fn soft_hashes_are_unique() {
        for (i, &(name, hash)) in SOFT_MATERIALS.iter().enumerate() {
            assert_ne!(hash, 0, "{name}");
            assert!(
                SOFT_MATERIALS[..i].iter().all(|&(_, h)| h != hash),
                "{name} repeats a material hash"
            );
        }
    }
}
