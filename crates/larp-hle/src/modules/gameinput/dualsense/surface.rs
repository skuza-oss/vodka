//! Ground material for surface-aware synthetic footsteps: a two-way class,
//! hard (fallback/default: tarmac, concrete, metal, wood, unknown) or soft
//! (grass, mud, dirt, sand, snow, gravel, leaves, water and cloth), probed
//! from the title's collision world.
//!
//! The weather thread polls the shape-test material hash every
//! [`PROBE_INTERVAL_MS`] while on foot in gameplay and the option is on,
//! using the same title native lock as the rain cover probe. A material hash
//! is resolved to its name from the title's material table; softness follows
//! the ground-family name tokens (with the hash list below as fallback). The
//! haptics player reads the class atomically when a step fires.

use std::sync::LazyLock;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use super::env;
use super::live;
use super::rain::{self, EntityHandle, ProbeVec};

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
/// The title's material manager pointer global (`+0x10` u16 mask, `+0x18`
/// u32 count, `+0x1c` u32 stride, `+0x20` table; entry name pointer at
/// `table + index * stride + 0x18`; the name's lower-case joaat is the hash).
const MATERIAL_MANAGER: usize = 0x0A9B_33C0;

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
    ("TERRAIN_GRASS_SHORT", 0x9afc_2efd),
    ("TERRAIN_GRAVEL_MEDIUM", 0xb1bc_8493),
    ("TERRAIN_GRAVEL_SMALL", 0x1000_9370),
    ("TERRAIN_LEAVES", 0xcc01_935d),
    ("TERRAIN_MUD_HARD", 0x7fe2_6a77),
    ("TERRAIN_MUD_SOFT", 0x5f53_fafd),
    ("TERRAIN_MULCH_ORANGE", 0x2372_30e5),
    ("TERRAIN_SNOW_COMPACT", 0xf728_8f7c),
    ("TRACK_SAND_LOOSE", 0xff74_82a1),
];

/// Name tokens of soft ground materials (the manager's material names are
/// uppercase with `_` separators; the title has more terrain materials than
/// the cached 105-name table lists, e.g. `TERRAIN_GRASS_SHORT`,
/// `TERRAIN_LEAVES`, `TERRAIN_GRAVEL_SMALL`/`_MEDIUM`).
const SOFT_NAME_TOKENS: &[&str] = &[
    "GRASS", "MUD", "DIRT", "SAND", "GRAVEL", "SNOW", "LEAVES", "LEAF", "MULCH",
    "QUICKSAND", "CLOTH", "FEATHER", "WATER", "FOLIAGE", "NEEDLES", "SOIL", "EARTH",
];

/// Whether a material name belongs to the soft ground class.
pub(super) fn is_soft_name(name: &str) -> bool {
    name.split('_').any(|token| SOFT_NAME_TOKENS.contains(&token))
}

/// Whether `material_hash` (with its resolved `name`, if the title table
/// answered) belongs to the soft ground class.
pub(super) fn is_soft_material(material_hash: u32, name: Option<&str>) -> bool {
    if material_hash == 0 {
        return false;
    }
    match name {
        Some(name) => is_soft_name(name),
        None => SOFT_MATERIALS.iter().any(|&(_, hash)| hash == material_hash),
    }
}

fn ptr_ok(addr: usize) -> bool {
    addr >= 0x1_0000 && (addr >> 47) == 0
}

/// Resolves a material hash to the manager's material name (joaat_lower of
/// the lower-cased name); `None` if the table cannot be read or has no match.
fn material_name(base: usize, material_hash: u32) -> Option<String> {
    if base == 0 || material_hash == 0 {
        return None;
    }
    // SAFETY: fixed title global; the manager, table and name pointers are
    // checked for plausible user-space addressing and lengths before reads.
    unsafe {
        let manager = ((base + MATERIAL_MANAGER) as *const usize).read_unaligned();
        if !ptr_ok(manager) {
            return None;
        }
        let count = ((manager + 0x18) as *const u32).read_unaligned();
        let stride = ((manager + 0x1c) as *const u32).read_unaligned();
        let table = ((manager + 0x20) as *const usize).read_unaligned();
        if count == 0 || count > 16_384 || stride < 0x20 || stride > 0x400 || !ptr_ok(table) {
            return None;
        }
        let len = (stride as usize).checked_mul(count as usize)?;
        if !ptr_ok(table.checked_add(len.checked_sub(1)?)?) {
            return None;
        }
        for i in 0..count as usize {
            let entry = table + i * stride as usize;
            let name_ptr = ((entry + 0x18) as *const usize).read_unaligned();
            if !ptr_ok(name_ptr) {
                continue;
            }
            let mut buf = [0u8; 96];
            let mut n = 0usize;
            while n < buf.len() {
                let b = *((name_ptr + n) as *const u8);
                if b == 0 {
                    break;
                }
                if !(0x20..=0x7e).contains(&b) {
                    n = 0;
                    break;
                }
                buf[n] = b;
                n += 1;
            }
            if n == 0 || n == buf.len() {
                continue;
            }
            let Ok(name) = std::str::from_utf8(&buf[..n]) else { continue };
            if joaat_lower(name) == material_hash {
                return Some(name.to_owned());
            }
        }
    }
    None
}

/// Standard GTA joaat of the lower-cased material name (the manager's
/// `0x04FC21D0` hash helper).
fn joaat_lower(name: &str) -> u32 {
    let mut h = 0u32;
    for b in name.bytes() {
        let b = b.to_ascii_lowercase();
        h = h.wrapping_add(u32::from(b));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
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
    last_name: Option<String>,
    last_soft: bool,
    known: bool,
    logged: bool,
    failed_logged: bool,
}

static STATE: Mutex<SurfaceState> = Mutex::new(SurfaceState {
    handle: 0,
    submitted_ms: 0,
    next_probe_ms: 0,
    last_hash: 0,
    last_name: None,
    last_soft: false,
    known: false,
    logged: false,
    failed_logged: false,
});

/// Updates the stored class from a probe's material hash (0: no/unusable hit
/// -> hard fallback), resolving the manager's material name when the hash
/// changes and logging the first result, name changes and class changes.
fn apply_material(state: &mut SurfaceState, base: usize, material_hash: u32) {
    let changed = !state.known || state.last_hash != material_hash;
    if changed {
        let name = material_name(base, material_hash);
        let soft = is_soft_material(material_hash, name.as_deref());
        state.last_name = name;
        state.last_soft = soft;
        state.last_hash = material_hash;
        state.known = true;
    }
    let soft = state.last_soft;
    let class = if soft { SOFT } else { HARD };
    let previous = SURFACE_CLASS.swap(class, Ordering::Relaxed);
    let name = state.last_name.as_deref().unwrap_or("?");
    if !state.logged || previous != class {
        state.logged = true;
        tracing::info!(
            material = format_args!("{material_hash:#010x}"),
            name,
            soft,
            "footsteps: ground surface"
        );
    } else if changed {
        tracing::debug!(
            material = format_args!("{material_hash:#010x}"),
            name,
            soft,
            "footsteps: ground material changed"
        );
    }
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
                apply_material(&mut state, base, if hit { material_hash } else { 0 });
            }
            0 => {
                state.handle = 0;
                apply_material(&mut state, base, 0);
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
            apply_material(&mut state, base, 0);
            return;
        };
        let handle = submit_ground_probe(base, ped, pos);
        state.next_probe_ms = now.saturating_add(PROBE_INTERVAL_MS);
        if handle == 0 {
            if !state.failed_logged {
                state.failed_logged = true;
                tracing::warn!("footsteps: ground surface probe unavailable; using hard steps");
            }
            apply_material(&mut state, base, 0);
        } else {
            state.handle = handle;
            state.submitted_ms = now;
            let (status, hit, material_hash) = poll_ground_probe(base, handle);
            match status {
                2 => {
                    state.handle = 0;
                    state.failed_logged = false;
                    apply_material(&mut state, base, if hit { material_hash } else { 0 });
                }
                0 => {
                    state.handle = 0;
                    apply_material(&mut state, base, 0);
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
            ("TERRAIN_GRASS_SHORT", 0x9afc_2efd),
            ("TERRAIN_LEAVES", 0xcc01_935d),
            ("TERRAIN_GRAVEL_SMALL", 0x1000_9370),
            ("TERRAIN_GRAVEL_MEDIUM", 0xb1bc_8493),
            ("PATH_DIRT_TRACK", 0x6c70_dca9),
            ("TRACK_SAND_LOOSE", 0xff74_82a1),
            ("TERRAIN_SNOW_COMPACT", 0xf728_8f7c),
            ("PATH_GRAVEL", 0x2e20_c734),
            ("LIQ_WATER", 0x520b_f466),
        ] {
            assert!(is_soft_material(hash, None), "{name} should be soft");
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
            assert!(!is_soft_material(hash, None), "{name} should be hard");
        }
    }

    #[test]
    fn resolved_material_names_use_soft_ground_tokens() {
        for name in [
            "TERRAIN_LEAVES",
            "TERRAIN_GRASS_SHORT",
            "TERRAIN_GRASS_CUSTOM",
            "TERRAIN_GRAVEL_SMALL",
            "TERRAIN_GRAVEL_MEDIUM",
            "TERRAIN_MUD_DEEP",
            "TRACK_SAND_LOOSE",
            "LIQ_WATER",
            "OBJ_FABRIC_CLOTH",
        ] {
            assert!(is_soft_name(name), "{name} should be soft");
        }
        for name in [
            "ROAD_TARMAC",
            "ROAD_CONCRETE",
            "PATH_BRICK",
            "TERRAIN_ROCK_MOSS",
            "TERRAIN_ICE",
            "VEH_BODY_METAL",
            "WOOD_SOLID_GENERIC",
            "DEFAULT",
        ] {
            assert!(!is_soft_name(name), "{name} should be hard");
        }
        assert!(is_soft_material(0xdead_beef, Some("TERRAIN_GRASS_CUSTOM")));
        assert!(!is_soft_material(0x9afc_2efd, Some("ROAD_TARMAC")));
    }

    #[test]
    fn joaat_lower_matches_known_material_hashes() {
        for (name, hash) in [
            ("TERRAIN_GRASS_GOLF", 0x9421_80d9),
            ("TERRAIN_GRASS_SHORT", 0x9afc_2efd),
            ("TERRAIN_LEAVES", 0xcc01_935d),
            ("TERRAIN_GRAVEL_SMALL", 0x1000_9370),
            ("TERRAIN_GRAVEL_MEDIUM", 0xb1bc_8493),
            ("PATH_GRAVEL", 0x2e20_c734),
            ("ROAD_TARMAC", 0x03a8_480d),
            ("DEFAULT", 0xe4df_46d5),
        ] {
            assert_eq!(joaat_lower(name), hash, "{name}");
            assert_eq!(joaat_lower(&name.to_ascii_lowercase()), hash, "{name} lower");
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
