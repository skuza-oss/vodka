//! Issue #2806 / larpcity/larp #3854: the constant-cost local shadows keep two atlases.
//! Atlas A (+576u, the PoissonDisc denoisers' input) stays in the console's
//! `min(class, 3) << 6 | round(63 * sqrt(v))` layout. Atlas B (+608u, the final atlas the
//! tiled lighting reads as byte / 255) holds linear visibility above the class,
//! `round(63 * v) << 2 | min(class, 3)`. The two translated screen-space writers get the
//! Atlas B repack in the lowering (`by_hash::Lowering::linear_shadow_atlas_b`), not through
//! code rules.
//!
//! Here, not in `src/`: `emit/by_hash.rs` is among `larp_shader::sources`, and
//! a test added to it would change the key of every kept translation.

use std::path::Path;

/// The older code rules (#3096) shifted both atlases of the two screen-space writers; the
/// lowering's Atlas B repack replaces them, and both at once would double-shift.
#[test]
fn translated_writers_have_no_code_shift_rules() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/emit/by_hash/code.rs");
    let text = std::fs::read_to_string(path).unwrap();
    for fnv in ["0x40c3_10aa_bce1_82f4", "0x342a_9848_c7dc_1377"] {
        assert!(!text.contains(&format!("fnv: {fnv},")), "code rule {fnv} still present");
    }
}

#[test]
fn replacements_keep_atlas_a_console_and_pack_atlas_b_linear() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
    if !dir.is_dir() {
        // vodka-rdna keeps no replacement shader sources (they come from VODKA's release).
        return;
    }
    let count = |code: &[&str], f: &dyn Fn(&str) -> bool| code.iter().filter(|l| f(l)).count();
    let linear = |l: &str| l.contains("mad(255.0f, saturate(") && l.contains("255u)");
    let sqrt_store = |l: &str| l.contains("mad(63.0f, sqrt(");
    // The older layout: sqrt(v) above the class.
    let sqrt_high = |l: &str| l.contains("mad(63.0f, sqrt(") && l.contains("<< 2u) |");
    let tracers = ["96ccb14ef981fd85", "0e64f14fae060d04", "002e93a6cc2aa355", "07c93bfb77fecebb", "dbdbf36298727135"];
    let denoisers = ["b1eb5db361c10621", "c07823591d4c66c0"];
    for hash in tracers.iter().chain(&denoisers) {
        let text = std::fs::read_to_string(dir.join(format!("{hash}.compute.hlsl"))).unwrap();
        let code: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
        let lin = count(&code, &linear);
        assert!(lin > 0, "{hash}: no linear Atlas B store");
        assert_eq!(count(&code, &sqrt_high), 0, "{hash}: sqrt(v) stored above the class");
        if tracers.contains(hash) {
            // Each console Atlas A store has its linear Atlas B twin, and history reads take
            // the linear layout (visibility in bits 7:2, class in 1:0).
            let a = count(&code, &sqrt_store);
            assert_eq!(a, lin, "{hash}: {a} Atlas A stores, {lin} Atlas B stores");
            assert_eq!(count(&code, &|l: &str| sqrt_store(l) && l.contains("<< 6u)")), a, "{hash}");
            assert!(count(&code, &|l: &str| l.contains(">> 2u) & 63u)")) > 0, "{hash}: no linear history read");
            assert_eq!(count(&code, &|l: &str| l.contains(">> 6u) & 3u)")), 0, "{hash}: class read at bit 6");
        }
    }
}

/// Full has one table entry for 64 pixels. Two individually constant
/// halves (top dark, bottom lit) must request a varying atlas tile.
#[test]
fn full_shadow_tile_combines_both_waves_before_allocating() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
    if !dir.is_dir() {
        return; // vodka-rdna uses the release pack.
    }
    let src = std::fs::read_to_string(dir.join("07c93bfb77fecebb.compute.hlsl")).unwrap();
    assert!(src.contains("[WaveSize(32)]") && src.contains("[numthreads(64, 1, 1)]"));
    assert!(src.contains("shadow_tile_any(_150 >> 5u, _13667 == 4294967295u)"));
    assert!(src.contains("return (shadowVotes[0] | shadowVotes[1]) != 0u;"));
    assert_eq!(src.matches("heap_rwtex2d_float(_13697)").count(), 1);
    assert!(src.contains("uint tileFlags = (_315 & 16u) | (_13684 ? 2u : 0u);"));
    assert!(src.contains("tileFlags |= 1u;"));
    assert!(src.contains("heap_rwtex2d_float(_13697)[uint2(_274, _275)] = asfloat(tileFlags);"));
    let (_, after_write) = src.split_once("shadowHalves[halfIndex] = part;").unwrap();
    let (sync, reduction) = after_write
        .split_once("ShadowTileStats a = shadowHalves[0], b = shadowHalves[1]")
        .unwrap();
    assert!(sync.contains("GroupMemoryBarrierWithGroupSync();"));
    for field in ["visibilityRange", "classRange"] {
        assert!(reduction.contains(&format!("min(a.{field}.x, b.{field}.x)")));
        assert!(reduction.contains(&format!("max(a.{field}.y, b.{field}.y)")));
        assert!(reduction.contains(&format!("tile.{field}.x == tile.{field}.y")));
    }
    assert!(reduction.contains("tile.moments = a.moments + b.moments;"));
    assert!(reduction.contains("tile.nearest = min(a.nearest, b.nearest);"));
    let (_, decision) = reduction
        .split_once("shadow_tile_stats(_150 >> 5u, _14790, _14767, _14769, distanceRatio)")
        .unwrap();
    let (stats, _) = decision.split_once("if (_14804 ? (_14818 || _14946) : _14946)").unwrap();
    assert!(stats.contains("float _14820 = tile.moments.x;"));
    assert!(stats.contains("float _14821 = tile.moments.y;"));
    assert!(!stats.contains("WaveActiveSum("));
}

/// DXC can sink a second ballot into each arm of the allocating branch, losing
/// the leader's bit from the other lanes' prefix counts (larpcity/larp #3958).
#[test]
fn local_shadow_allocations_reuse_the_ballot_that_reserved_the_slots() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
    if !dir.is_dir() {
        return; // vodka-rdna uses the release pack.
    }
    // (predicate, ballot before the atomic, mask used for the prefix) for
    // the atlas allocation and then for the 12-byte denoiser records.
    for (hash, sites) in [
        ("002e93a6cc2aa355", [(17684, 17685, 17706), (17749, 17750, 17769)]),
        ("0e64f14fae060d04", [(19378, 19379, 19400), (19446, 19447, 19466)]),
        ("96ccb14ef981fd85", [(22448, 22449, 22470), (22516, 22517, 22536)]),
        ("dbdbf36298727135", [(33430, 33431, 33460), (33514, 33515, 33546)]),
    ] {
        let text = std::fs::read_to_string(dir.join(format!("{hash}.compute.hlsl"))).unwrap();
        for (predicate, mask, prefix) in sites {
            let ballot = format!("WaveActiveBallot(_{predicate})");
            assert_eq!(text.matches(&ballot).count(), 1, "{hash}: {ballot}");
            let take = format!("uint4 _{mask} = {ballot};");
            let reuse = format!("uint4 _{prefix} = _{mask};");
            let branch = text
                .split_once(&take)
                .and_then(|(_, tail)| tail.split_once(&reuse))
                .unwrap_or_else(|| panic!("{hash}: expected {take} before {reuse}"))
                .0;
            assert!(branch.contains(".InterlockedAdd("), "{hash}: {ballot}");
        }
    }
}

#[test]
fn shadow_candidates_keep_shifted_vector_loads_and_validate_rays_before_tracing() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
    if !dir.is_dir() {
        return;
    }
    let text = std::fs::read_to_string(dir.join("trace_shadow_rays.hlsli")).unwrap();
    for (load, count) in [
        ("records.Load2(shadow_rays_shift_off(records_shift,", 1),
        ("records.Load4(shadow_rays_shift_off(records_shift,", 1),
        ("palette.Load3(shadow_rays_shift_off(palette_shift,", 2),
        ("buf_11832.Load2(shift_11832)", 1),
        ("buf_11832.Load2(shadow_rays_shift_off(shift_11832,", 1),
        ("buf_11938.Load2(shadow_rays_shift_off(shift_11938,", 6),
    ] {
        assert_eq!(text.matches(load).count(), count, "{load}");
    }
    for slot in ["_11832", "_11938"] {
        assert!(text.contains(&format!("ResourceDescriptorHeap[NonUniformResourceIndex({slot})]")));
    }
    let (before, _) = text.split_once("q.TraceRayInline(").unwrap();
    let (_, guard) = before.split_once("float t0 = max(tmin, 0.0f);").unwrap();
    assert!(guard.contains("!(t0 < tmax) || isnan(tmin) || any(isnan(origin)) || any(isnan(direction))"));
    assert!(guard.contains("return h;"));
    assert!(guard.contains("RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES"));
    assert!(guard.contains("RayDesc ray = { origin, t0, direction, tmax };"));
}

#[test]
fn local_shadow_tiles_read_the_entry_from_their_own_writer() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
    if !dir.is_dir() {
        return;
    }
    let helper = std::fs::read_to_string(dir.join("trace_shadow_rays.hlsli")).unwrap();
    assert!(helper.contains("WaveActiveBallot(true).x & (1u << leader)"));
    assert!(helper.contains("WaveReadLaneAt(entry, live ? leader : WaveGetLaneIndex())"));
    assert!(helper.contains("return live ? value : 0u;"));

    // Reconstruct the existing writer predicates from the lane swizzles.
    // Quarter interleaves its two tiles in rows 0,2 and 1,3. Eighth has
    // four independent rows. Each must read its own slot even if an earlier
    // row got a constant visibility instead of an allocation.
    for (hash, tiles, source, value, old) in [
        ("002e93a6cc2aa355", 1, "0u", "_17861", "_79[512u]"),
        ("dbdbf36298727135", 1, "0u", "_33649", "_77[512u]"),
        ("0e64f14fae060d04", 2, "_261 << 3u", "_19544", "_91[_19578]"),
        ("96ccb14ef981fd85", 4, "_237 << 3u", "_22614", "_92[_22651]"),
    ] {
        let text = std::fs::read_to_string(dir.join(format!("{hash}.compute.hlsl"))).unwrap();
        assert!(text.contains("[WaveSize(32)]") && text.contains("[numthreads(32, 1, 1)]"));
        let (_, tail) = text.split_once(&format!("tile_entry = {value};")).unwrap();
        let call = format!("uint atlas_entry = shadow_rays_tile_entry(tile_entry, {source});");
        let (_, stores) = tail.split_once(&call).unwrap();
        assert!(stores.contains("255u < atlas_entry") && stores.contains("4294967040u + atlas_entry"));
        assert!(!text.contains(old), "{hash}");

        let mut writers = vec![vec![]; tiles];
        for lane in 0..32 {
            let x = lane % 8;
            let y = lane / 8;
            let col = (((y << 2) & 4) | (x & 1)) + ((x >> 1) & 2);
            let row = (x >> 1) & 1;
            let (tile, writes) = match tiles {
                1 => (0, ((lane / 4) << 2) + (lane % 4) == 0),
                2 => (col >> 2, ((col & 3) | (((y & 2) | row) << 2)) == 0),
                _ => ((col >> 2) + (y & 2), ((col & 3) | (row << 2)) == 0),
            };
            if writes {
                writers[tile].push(lane);
            }
        }
        for (tile, lanes) in writers.iter().enumerate() {
            assert_eq!(lanes, &[tile << 3], "{hash} tile {tile}");
        }
    }
}
