//! What the launcher knows of the PC: its graphics adapters in Windows'
//! orders (the first for performance is the card the game runs on once
//! vodka.exe has the High performance preference, and the one the Setup tab
//! describes), whether that card has DLSS Multi Frame Generation of its own,
//! and the CPU's cores by class with the processors the runtime binds the
//! game's own threads to (`crates/larp-hle/src/modules/placement.rs`).

use std::path::Path;

use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    pub gpu: Option<String>,
    vram_bytes: Option<usize>,
    logical_cores: usize,
    os: String,
    /// The GeForce RTX series of `gpu` ([`rtx_series`]).
    pub rtx_series: Option<u32>,
    /// DLSS Multi Frame Generation comes with the card ([`native_mfg`]).
    pub native_mfg: bool,
    /// The CPU's cores by class, where Windows describes them.
    pub cpu: Option<CpuLayout>,
    /// Rendering threads suggested for this CPU ([`render_threads`]).
    pub render_threads: Option<u32>,
}

/// NVIDIA's PCI vendor id.
pub const NVIDIA: u32 = 0x10de;

/// A hardware graphics adapter as DXGI describes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Adapter {
    pub name: String,
    pub vendor: u32,
    /// Its locally unique id (`AdapterLuid`: low and high part), the same
    /// adapter's in both orders until Windows restarts.
    pub luid: (u32, i32),
    pub dedicated_memory: usize,
    /// The user-mode driver version (`a.b.c.d` in 16-bit parts), NVIDIA's only.
    pub driver_version: Option<u64>,
}

/// Windows' orders of the adapters (`IDXGIFactory6::EnumAdapterByGpuPreference`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuOrder {
    /// Discrete before integrated: the High performance choice first.
    HighPerformance,
    /// Integrated before discrete: the Power saving choice first.
    MinimumPower,
}

/// Whether an adapter is a GPU a game can run on: no software rasterizer
/// (Microsoft Basic Render Driver), and no virtual display adapter (Parsec,
/// remote desktop: no video memory of its own) unless it is NVIDIA's, AMD's
/// or Intel's. The one filter of the Play tab, PC Setup and the launch.
fn hardware_adapter(software: bool, dedicated_memory: usize, vendor: u32) -> bool {
    !software && (dedicated_memory > 0 || matches!(vendor, NVIDIA | 0x1002 | 0x8086))
}

/// The hardware adapters ([`hardware_adapter`]) in `order`; `None` where DXGI
/// is unavailable, or cannot sort them for power (before Windows 10 1803,
/// where the high-performance order is DXGI's plain one).
#[cfg(windows)]
pub fn adapters(order: GpuOrder) -> Option<Vec<Adapter>> {
    use windows::{
        Win32::Graphics::Dxgi::{
            CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
            DXGI_GPU_PREFERENCE_MINIMUM_POWER, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1, IDXGIFactory6,
        },
        core::Interface,
    };

    let preference = match order {
        GpuOrder::HighPerformance => DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
        GpuOrder::MinimumPower => DXGI_GPU_PREFERENCE_MINIMUM_POWER,
    };
    // SAFETY: plain DXGI queries; DXGI fills the descriptors.
    unsafe {
        let factory = CreateDXGIFactory1::<IDXGIFactory1>().ok()?;
        let sorted = factory.cast::<IDXGIFactory6>().ok();
        if sorted.is_none() && order == GpuOrder::MinimumPower {
            return None;
        }
        let list = (0u32..)
            .map_while(|index| match &sorted {
                Some(factory) => factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(index, preference).ok(),
                None => factory.EnumAdapters1(index).ok(),
            })
            .filter_map(|adapter| adapter.GetDesc1().ok().map(|desc| (adapter, desc)))
            .filter(|(_, desc)| {
                hardware_adapter(
                    desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0,
                    desc.DedicatedVideoMemory,
                    desc.VendorId,
                )
            })
            .map(|(adapter, desc)| Adapter {
                name: String::from_utf16_lossy(&desc.Description).trim_end_matches('\0').to_owned(),
                vendor: desc.VendorId,
                luid: (desc.AdapterLuid.LowPart, desc.AdapterLuid.HighPart),
                dedicated_memory: desc.DedicatedVideoMemory,
                driver_version: (desc.VendorId == NVIDIA)
                    .then(|| adapter.CheckInterfaceSupport(&IDXGIDevice::IID).ok())
                    .flatten()
                    .map(|version| version as u64),
            })
            .collect();
        Some(list)
    }
}

#[cfg(not(windows))]
pub fn adapters(_order: GpuOrder) -> Option<Vec<Adapter>> {
    None
}

/// The CPU's cores by efficiency class: the fastest class are the
/// performance cores (all of them on a CPU of one kind), the slower ones
/// the efficiency cores of hybrid CPUs; and where the runtime puts the
/// game's threads and its own background work (`placement.rs`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuLayout {
    pub performance_cores: u32,
    pub performance_threads: u32,
    pub efficiency_cores: u32,
    pub efficiency_threads: u32,
    /// Logical processors the game's own threads run on: the fastest cores
    /// under the largest L3 cache, or every processor the process may use
    /// where those are all of them, or `LARP_CORES` asks for no binding.
    /// (Before Windows 11 and Windows Server 2022 a process runs in one
    /// processor group: on PCs with several, the processors of the launcher's.)
    pub game_threads: u32,
    /// The runtime binds the game's threads to `game_threads` processors,
    /// fewer than the process may use.
    pub bound: bool,
    /// Bound to one of several equally large L3 caches (the first with the
    /// console's processors), not to a larger one.
    pub equal_caches: bool,
    /// The game's threads run on performance cores only.
    pub performance_only: bool,
    /// The runtime moves its background work (decompression, shader
    /// workers) to the efficiency cores.
    pub background_efficiency: bool,
    /// The launcher, and the game it starts, may only use efficiency cores
    /// (a processor affinity rule).
    pub efficiency_only: bool,
}

impl CpuLayout {
    pub fn hybrid(&self) -> bool {
        self.efficiency_cores > 0
    }
}

/// The series of a GeForce RTX card from its name: "NVIDIA GeForce RTX 5050
/// Laptop GPU" is 50, "GeForce RTX 4070 Ti SUPER" 40. `None` for any other
/// name, workstation cards included ("NVIDIA RTX 5000 Ada Generation" is an
/// RTX 40-class card, "Quadro RTX 5000" an RTX 20-class one).
pub fn rtx_series(gpu: &str) -> Option<u32> {
    let lower = gpu.to_ascii_lowercase();
    let at = lower.find("geforce rtx ")? + "geforce rtx ".len();
    let model = lower[at..].split(|c: char| !c.is_ascii_alphanumeric()).next()?;
    // Four digits: the series, then the tier (2060, 3080, 4090, 5050).
    (model.len() == 4 && model.bytes().all(|b| b.is_ascii_digit()))
        .then(|| model[..2].parse().ok())
        .flatten()
}

/// Whether the card named `gpu` generates up to three frames to each of the
/// game's through DLSS itself (DLSS Multi Frame Generation: GeForce RTX 50
/// and later, and the Blackwell workstation cards, "NVIDIA RTX PRO 6000
/// Blackwell ..."). Streamline reports that most, and the runtime holds to
/// what Streamline reports unless the MFG Unlocker is loaded
/// (`crates/larp-gpu/src/dlssfg.rs`, `available_dlss`).
pub fn native_multi_frame_generation(gpu: &str) -> bool {
    if rtx_series(gpu).is_some_and(|series| series >= 50) {
        return true;
    }
    let lower = gpu.to_ascii_lowercase();
    lower.contains("rtx pro") && lower.contains("blackwell")
}

/// Whether the game gets DLSS Multi Frame Generation from the card on this
/// PC: there is an NVIDIA card and every one has it
/// ([`native_multi_frame_generation`]); with an older NVIDIA card beside an
/// RTX 50, the game may run on either.
pub fn native_mfg(adapters: &[Adapter]) -> bool {
    let mut nvidia = adapters.iter().filter(|adapter| adapter.vendor == NVIDIA).peekable();
    nvidia.peek().is_some() && nvidia.all(|adapter| native_multi_frame_generation(&adapter.name))
}

/// Rendering threads (the title's recording threads,
/// `LARP_SUBRENDER_WORKERS`: 5 to 8) for `game_threads` processors: two of
/// them are kept for the title's main and render threads, which run on the
/// same processors. 8 on six cores with two threads each (the README's
/// benchmark PC), 6 on four, 5 below.
pub fn render_threads(game_threads: u32) -> u32 {
    game_threads.saturating_sub(2).clamp(5, 8)
}

/// Processors the console gives a title (`placement.rs`).
const CONSOLE_PROCESSORS: u32 = 14;

/// What the environment asks of the runtime's placement (`placement.rs`'s
/// `mode` and `background_ecores_enabled`; the launcher passes both
/// variables through to vodka.exe).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Placement {
    /// `LARP_CORES` is unset or `fast` (not `title` or `free`): the game's
    /// threads are bound.
    bind: bool,
    /// `LARP_BG_ECORES` is not `0`, `off` or `false`.
    background: bool,
}

impl Placement {
    /// No `LARP_CORES` or `LARP_BG_ECORES`.
    #[cfg(test)]
    const DEFAULT: Self = Self { bind: true, background: true };

    fn from_env() -> Self {
        let cores = std::env::var("LARP_CORES");
        let background = std::env::var("LARP_BG_ECORES").ok();
        Self {
            bind: !matches!(cores.as_deref().map(str::trim), Ok("title" | "free")),
            background: !matches!(
                background.as_deref().map(str::trim),
                Some("0" | "off" | "false" | "OFF" | "FALSE")
            ),
        }
    }
}

/// `placement.rs`'s `spare_cores`: the slower processors, where there are
/// four or more of them and four or more of the fastest.
fn spare_cores(allowed: u64, fast: u64) -> u64 {
    let slow = allowed & !fast;
    if slow.count_ones() >= 4 && (allowed & fast).count_ones() >= 4 { slow } else { 0 }
}

/// The CPU's layout from each core's (efficiency class, processor group,
/// processor mask), each L3 cache's (size, processor mask) in group 0, and
/// the processors the process may run on (a child process gets its
/// parent's): the selection of `placement.rs`'s `better`, `chosen` and
/// `spare_cores`.
fn layout(cores: &[(u8, u16, u64)], caches: &[(u64, u64)], allowed: u64, placement: Placement) -> Option<CpuLayout> {
    let fastest = cores.iter().map(|core| core.0).max()?;
    let mut layout = CpuLayout::default();
    let (mut fast, mut every, mut one_group) = (0u64, 0u64, true);
    for &(class, group, mask) in cores {
        if class == fastest {
            layout.performance_cores += 1;
            layout.performance_threads += mask.count_ones();
        } else {
            layout.efficiency_cores += 1;
            layout.efficiency_threads += mask.count_ones();
        }
        if group != 0 {
            one_group = false;
        } else {
            every |= mask;
            if class == fastest {
                fast |= mask;
            }
        }
    }
    if !one_group || fast == 0 {
        // Processors in more than one group: nothing is bound.
        layout.game_threads = layout.performance_threads + layout.efficiency_threads;
        return Some(layout);
    }
    let allowed = if allowed == 0 { every } else { allowed };
    let caches: Vec<(u64, u64)> = caches.iter().copied().filter(|cache| cache.1 & fast != 0).collect();
    let (under, one_of_equal) = largest_cache_mask(&caches, fast);
    let better = if under & fast != 0 { under & fast } else { fast };
    let wanted = better & allowed;
    // Where the better cores are none or all of what the process may use,
    // nothing is bound.
    layout.bound = placement.bind && wanted != 0 && wanted != allowed;
    layout.equal_caches = layout.bound && one_of_equal;
    let game = if layout.bound { wanted } else { allowed };
    layout.game_threads = game.count_ones();
    layout.performance_only = game & !fast == 0;
    layout.efficiency_only = allowed & fast == 0;
    layout.background_efficiency = layout.bound && placement.background && spare_cores(allowed, fast) != 0;
    Some(layout)
}

/// The processors under the largest L3 cache(s), restricted to the fastest
/// class (`placement.rs`'s `largest_cache_mask`): one domain of equally
/// sized ones when it alone has the console's processors (then `true`),
/// else their union.
fn largest_cache_mask(caches: &[(u64, u64)], fast: u64) -> (u64, bool) {
    let Some(largest) = caches.iter().filter(|(_, mask)| mask & fast != 0).map(|(size, _)| *size).max() else {
        return (0, false);
    };
    let mut masks: Vec<u64> = caches
        .iter()
        .filter(|(size, mask)| *size == largest && mask & fast != 0)
        .map(|(_, mask)| mask & fast)
        .collect();
    masks.sort_unstable();
    masks.dedup();
    masks.sort_unstable_by_key(|mask| mask.trailing_zeros());
    if masks.len() > 1
        && let Some(mask) = masks.iter().copied().find(|mask| mask.count_ones() >= CONSOLE_PROCESSORS)
    {
        return (mask, true);
    }
    (masks.into_iter().fold(0, |all, mask| all | mask), false)
}

/// The `n` little-endian bytes of `bytes` at `at` as a number.
fn word(bytes: &[u8], at: usize, n: usize) -> u64 {
    bytes[at..at + n].iter().rev().fold(0u64, |value, &byte| value << 8 | u64::from(byte))
}

/// The entries of `relation` in a `GetLogicalProcessorInformationEx` buffer
/// (each `SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX` starts with its relation
/// and its size); `None` for a malformed buffer.
fn entries(bytes: &[u8], relation: u32) -> Option<Vec<&[u8]>> {
    let mut found = Vec::new();
    let mut at = 0;
    while at + 8 <= bytes.len() {
        let size = word(bytes, at + 4, 4) as usize;
        if size < 8 || at + size > bytes.len() {
            return None;
        }
        if word(bytes, at, 4) == u64::from(relation) {
            found.push(&bytes[at..at + size]);
        }
        at += size;
    }
    Some(found)
}

/// Each core's (efficiency class, group, processor mask) from its
/// `PROCESSOR_RELATIONSHIP`: the class at 9, one group's mask at 32 and
/// its number at 40.
fn core_entries(entries: &[&[u8]]) -> Option<Vec<(u8, u16, u64)>> {
    entries
        .iter()
        .map(|entry| {
            (entry.len() >= 48 && word(entry, 30, 2) == 1)
                .then(|| (entry[9], word(entry, 40, 2) as u16, word(entry, 32, 8)))
        })
        .collect()
}

/// Each L3 cache's (size, processor mask) in group 0 from its
/// `CACHE_RELATIONSHIP`: the level at 8, the size at 12, the processors'
/// mask at 40 and their group at 48.
fn l3_entries(entries: &[&[u8]]) -> Vec<(u64, u64)> {
    entries
        .iter()
        .filter(|entry| entry.len() >= 56 && entry[8] == 3 && word(entry, 48, 2) == 0)
        .map(|entry| (word(entry, 12, 4), word(entry, 40, 8)))
        .collect()
}

/// The CPU's layout as Windows describes it, for this process's processors
/// and the placement this process's environment asks of the runtime.
#[cfg(windows)]
pub fn cpu_layout() -> Option<CpuLayout> {
    use windows::Win32::System::{
        SystemInformation::{
            GetLogicalProcessorInformationEx, LOGICAL_PROCESSOR_RELATIONSHIP, RelationCache,
            RelationProcessorCore,
        },
        Threading::{GetCurrentProcess, GetProcessAffinityMask},
    };

    fn described(relation: LOGICAL_PROCESSOR_RELATIONSHIP) -> Option<Vec<u8>> {
        let mut len = 0u32;
        // SAFETY: a size query without a buffer, then a buffer of that many
        // bytes (8-byte aligned for the masks) for Windows to fill.
        unsafe {
            let _ = GetLogicalProcessorInformationEx(relation, None, &mut len);
            if len == 0 {
                return None;
            }
            let mut words = vec![0u64; (len as usize).div_ceil(8)];
            GetLogicalProcessorInformationEx(relation, Some(words.as_mut_ptr().cast()), &mut len).ok()?;
            Some(words.iter().flat_map(|w| w.to_le_bytes()).take(len as usize).collect())
        }
    }

    let cores = described(RelationProcessorCore)?;
    let cores = core_entries(&entries(&cores, RelationProcessorCore.0 as u32)?)?;
    let caches = described(RelationCache).unwrap_or_default();
    let caches = entries(&caches, RelationCache.0 as u32).map(|e| l3_entries(&e)).unwrap_or_default();
    let (mut allowed, mut system) = (0usize, 0usize);
    // SAFETY: the pseudo handle of this process and two masks to fill.
    if unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut allowed, &mut system) }.is_err() {
        allowed = 0;
    }
    let mut layout = layout(&cores, &caches, allowed as u64, Placement::from_env())?;
    // Before Windows 11 and Windows Server 2022 (build 20348) a process, and
    // the game it starts, runs in one processor group: with several, count
    // the processors of this one.
    if cores.iter().any(|core| core.1 != 0) && allowed != 0 && windows_build().is_some_and(|build| build < 20348) {
        layout.game_threads = allowed.count_ones();
    }
    Some(layout)
}

#[cfg(not(windows))]
pub fn cpu_layout() -> Option<CpuLayout> {
    None
}

/// Windows' build number (22000 and later: Windows 11).
#[cfg(windows)]
pub fn windows_build() -> Option<u32> {
    use windows::{Wdk::System::SystemServices::RtlGetVersion, Win32::System::SystemInformation::OSVERSIONINFOW};

    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: ntdll fills the sized version structure.
    unsafe { RtlGetVersion(&mut version) }.is_ok().then_some(version.dwBuildNumber)
}

#[cfg(not(windows))]
pub fn windows_build() -> Option<u32> {
    None
}

#[cfg(windows)]
fn os() -> String {
    use windows::{Wdk::System::SystemServices::RtlGetVersion, Win32::System::SystemInformation::OSVERSIONINFOW};

    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // ntdll fills the sized version structure.
    if unsafe { RtlGetVersion(&mut version) }.is_ok() {
        let name = if version.dwBuildNumber >= 22000 { "Windows 11" } else { "Windows" };
        format!("{name} · {}.{}.{}", version.dwMajorVersion, version.dwMinorVersion, version.dwBuildNumber)
    } else {
        "Windows".into()
    }
}

#[cfg(not(windows))]
fn os() -> String {
    std::env::consts::OS.to_owned()
}

/// Bytes free to this user on the drive holding `path` (its nearest folder
/// that exists).
#[cfg(windows)]
pub fn free_bytes(path: &Path) -> Option<u64> {
    use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::HSTRING};

    let folder = path.ancestors().find(|folder| folder.is_dir())?;
    let mut free = 0u64;
    // SAFETY: a NUL-terminated folder name and one number for Windows to fill.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder.as_os_str()), Some(&raw mut free), None, None) }.ok()?;
    Some(free)
}

#[cfg(not(windows))]
pub fn free_bytes(_path: &Path) -> Option<u64> {
    None
}

pub fn detect() -> Hardware {
    let adapters = adapters(GpuOrder::HighPerformance).unwrap_or_default();
    let gpu = adapters.first();
    let cpu = cpu_layout();
    Hardware {
        rtx_series: gpu.and_then(|gpu| rtx_series(&gpu.name)),
        native_mfg: native_mfg(&adapters),
        vram_bytes: gpu.map(|gpu| gpu.dedicated_memory),
        gpu: gpu.map(|gpu| gpu.name.clone()),
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os: os(),
        render_threads: cpu.map(|cpu| render_threads(cpu.game_threads)),
        cpu,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtx_series_comes_from_geforce_model_numbers_only() {
        for (name, series) in [
            ("NVIDIA GeForce RTX 5050 Laptop GPU", Some(50)),
            ("NVIDIA GeForce RTX 5090 D", Some(50)),
            ("NVIDIA GeForce RTX 4070 Ti SUPER", Some(40)),
            ("NVIDIA GeForce RTX 3060", Some(30)),
            ("NVIDIA GeForce RTX 2080 SUPER", Some(20)),
            ("NVIDIA GeForce RTX 3050 Ti Laptop GPU", Some(30)),
            ("NVIDIA RTX 5000 Ada Generation", None),
            ("NVIDIA RTX PRO 6000 Blackwell Workstation Edition", None),
            ("Quadro RTX 5000", None),
            ("NVIDIA RTX A4000", None),
            ("NVIDIA GeForce GTX 1660 SUPER", None),
            ("NVIDIA GeForce RTX 50", None),
            ("NVIDIA GeForce RTX 50900", None),
            ("AMD Radeon RX 7900 XTX", None),
            ("Intel(R) Arc(TM) B580 Graphics", None),
        ] {
            assert_eq!(rtx_series(name), series, "{name}");
        }
    }

    #[test]
    fn multi_frame_generation_is_native_on_blackwell_cards_only() {
        for (name, native) in [
            ("NVIDIA GeForce RTX 5050 Laptop GPU", true),
            ("NVIDIA GeForce RTX 5090 D v2", true),
            ("NVIDIA RTX PRO 6000 Blackwell Workstation Edition", true),
            ("NVIDIA RTX PRO 5000 Blackwell Generation Laptop GPU", true),
            ("NVIDIA GeForce RTX 4090", false),
            ("NVIDIA RTX 5000 Ada Generation", false),
            ("Quadro RTX 5000", false),
            ("NVIDIA GeForce RTX 50", false),
        ] {
            assert_eq!(native_multi_frame_generation(name), native, "{name}");
        }
        let card = |name: &str, vendor: u32| Adapter { name: name.into(), vendor, ..Default::default() };
        let rtx50 = card("NVIDIA GeForce RTX 5050 Laptop GPU", NVIDIA);
        let intel = card("Intel(R) Graphics", 0x8086);
        assert!(native_mfg(&[rtx50.clone(), intel.clone()]));
        // An older NVIDIA card beside it may run the game: not native.
        assert!(!native_mfg(&[rtx50, card("NVIDIA GeForce RTX 3060", NVIDIA)]));
        assert!(!native_mfg(&[intel]));
        assert!(!native_mfg(&[]));
    }

    #[test]
    fn virtual_and_software_adapters_are_no_gpus() {
        assert!(hardware_adapter(false, 8 << 30, NVIDIA));
        // An integrated GPU has no memory of its own but is a GPU.
        assert!(hardware_adapter(false, 128 << 20, 0x8086) && hardware_adapter(false, 0, 0x8086));
        // Microsoft Basic Render Driver; a remote-desktop display adapter.
        assert!(!hardware_adapter(true, 0, 0x1414));
        assert!(!hardware_adapter(false, 0, 0x1414));
    }

    #[test]
    fn render_threads_keep_two_processors_for_the_main_and_render_threads() {
        assert_eq!(render_threads(4), 5);
        assert_eq!(render_threads(7), 5);
        assert_eq!(render_threads(8), 6);
        assert_eq!(render_threads(9), 7);
        assert_eq!(render_threads(12), 8);
        assert_eq!(render_threads(32), 8);
    }

    /// A `PROCESSOR_RELATIONSHIP` entry as Windows lays it out.
    fn core(class: u8, group: u16, mask: u64) -> Vec<u8> {
        let mut entry = vec![0u8; 48];
        entry[4..8].copy_from_slice(&48u32.to_le_bytes());
        entry[9] = class;
        entry[30..32].copy_from_slice(&1u16.to_le_bytes());
        entry[32..40].copy_from_slice(&mask.to_le_bytes());
        entry[40..42].copy_from_slice(&group.to_le_bytes());
        entry
    }

    /// A `CACHE_RELATIONSHIP` entry as Windows lays it out.
    fn cache(level: u8, size: u32, mask: u64) -> Vec<u8> {
        let mut entry = vec![0u8; 56];
        entry[..4].copy_from_slice(&2u32.to_le_bytes());
        entry[4..8].copy_from_slice(&56u32.to_le_bytes());
        entry[8] = level;
        entry[12..16].copy_from_slice(&size.to_le_bytes());
        entry[38..40].copy_from_slice(&1u16.to_le_bytes());
        entry[40..48].copy_from_slice(&mask.to_le_bytes());
        entry
    }

    fn placed(cores: &[Vec<u8>], caches: &[Vec<u8>], allowed: u64, placement: Placement) -> Option<CpuLayout> {
        let cores = cores.concat();
        let caches = caches.concat();
        layout(&core_entries(&entries(&cores, 0)?)?, &l3_entries(&entries(&caches, 2)?), allowed, placement)
    }

    fn parsed(cores: &[Vec<u8>], caches: &[Vec<u8>], allowed: u64) -> Option<CpuLayout> {
        placed(cores, caches, allowed, Placement::DEFAULT)
    }

    /// Core 5 210H: four P-cores with two threads (0-7), four E-cores (8-11), one L3.
    fn core_5_210h() -> (Vec<Vec<u8>>, [Vec<u8>; 2]) {
        let mut cores: Vec<Vec<u8>> = (0..4).map(|i| core(1, 0, 0b11 << (2 * i))).collect();
        cores.extend((8..12).map(|i| core(0, 0, 1 << i)));
        (cores, [cache(2, 1 << 20, 0b11), cache(3, 12 << 20, 0xfff)])
    }

    #[test]
    fn hybrid_cpus_run_the_game_on_their_performance_cores() {
        let (cores, l3) = core_5_210h();
        let cpu = parsed(&cores, &l3, 0xfff).unwrap();
        assert_eq!(
            cpu,
            CpuLayout {
                performance_cores: 4,
                performance_threads: 8,
                efficiency_cores: 4,
                efficiency_threads: 4,
                game_threads: 8,
                bound: true,
                performance_only: true,
                background_efficiency: true,
                efficiency_only: false,
                equal_caches: false,
            }
        );
        assert!(cpu.hybrid());
        assert_eq!(render_threads(cpu.game_threads), 6);
        // A launcher kept off the E-cores: nothing left to bind, the game has the P-cores.
        let p_only = parsed(&cores, &l3, 0xff).unwrap();
        assert_eq!((p_only.game_threads, p_only.bound, p_only.performance_only), (8, false, true));
        assert!(!p_only.background_efficiency);
        // A launcher kept on the E-cores: so is the game.
        let e_only = parsed(&cores, &l3, 0xf00).unwrap();
        assert_eq!((e_only.game_threads, e_only.bound, e_only.efficiency_only), (4, false, true));
        assert!(!e_only.performance_only && !e_only.background_efficiency);
    }

    #[test]
    fn the_environment_changes_the_placement_as_the_runtime_reads_it() {
        let (cores, l3) = core_5_210h();
        // LARP_CORES=title or free: nothing bound, the game on all twelve threads.
        let free = placed(&cores, &l3, 0xfff, Placement { bind: false, background: true }).unwrap();
        assert_eq!((free.game_threads, free.bound, free.performance_only), (12, false, false));
        assert!(!free.background_efficiency);
        // LARP_BG_ECORES=0: bound, background work left where it is.
        let kept = placed(&cores, &l3, 0xfff, Placement { bind: true, background: false }).unwrap();
        assert_eq!((kept.game_threads, kept.bound, kept.background_efficiency), (8, true, false));
    }

    #[test]
    fn background_work_moves_only_with_four_fast_and_four_slow_processors() {
        // Pentium Gold 8505: one P-core with two threads, four E-cores.
        let mut cores = vec![core(1, 0, 0b11)];
        cores.extend((2..6).map(|i| core(0, 0, 1 << i)));
        let cpu = parsed(&cores, &[cache(3, 8 << 20, 0x3f)], 0x3f).unwrap();
        assert_eq!((cpu.game_threads, cpu.bound, cpu.performance_only), (2, true, true));
        assert!(!cpu.background_efficiency);
    }

    #[test]
    fn cores_of_one_kind_are_all_the_games() {
        // Six cores with two threads each, one L3 (Ryzen 5 7600).
        let cores: Vec<Vec<u8>> = (0..6).map(|i| core(0, 0, 0b11 << (2 * i))).collect();
        let cpu = parsed(&cores, &[cache(3, 32 << 20, 0xfff)], 0xfff).unwrap();
        assert_eq!((cpu.performance_cores, cpu.performance_threads, cpu.efficiency_cores), (6, 12, 0));
        assert!(!cpu.hybrid());
        assert_eq!((cpu.game_threads, cpu.bound, cpu.performance_only), (12, false, true));
        assert_eq!(render_threads(cpu.game_threads), 8);
    }

    #[test]
    fn the_larger_l3_wins_on_cpus_with_two_cache_sizes() {
        // Two eight-core dies, the first with the larger cache (Ryzen 9 7950X3D).
        let cores: Vec<Vec<u8>> = (0..16).map(|i| core(0, 0, 0b11 << (2 * i))).collect();
        let caches = [cache(3, 96 << 20, 0xffff), cache(3, 32 << 20, 0xffff_0000)];
        let cpu = parsed(&cores, &caches, 0xffff_ffff).unwrap();
        assert_eq!((cpu.game_threads, cpu.bound, cpu.equal_caches), (16, true, false));
        // Two dies with equal caches (Ryzen 9 7950X): the first, as it alone has the console's processors.
        let caches = [cache(3, 32 << 20, 0xffff), cache(3, 32 << 20, 0xffff_0000)];
        let cpu = parsed(&cores, &caches, 0xffff_ffff).unwrap();
        assert_eq!((cpu.game_threads, cpu.bound, cpu.equal_caches), (16, true, true));
        // Equal caches too small for the console's processors: their union, nothing bound.
        let cores: Vec<Vec<u8>> = (0..8).map(|i| core(0, 0, 0b11 << (2 * i))).collect();
        let caches = [cache(3, 16 << 20, 0xff), cache(3, 16 << 20, 0xff00)];
        assert_eq!(parsed(&cores, &caches, 0xffff).unwrap().game_threads, 16);
    }

    #[test]
    fn processors_in_several_groups_bind_nothing() {
        let cores = [core(1, 0, 0b11), core(1, 1, 0b11), core(0, 1, 0b100)];
        let cpu = parsed(&cores, &[], u64::MAX).unwrap();
        assert_eq!((cpu.performance_threads, cpu.efficiency_threads, cpu.game_threads), (4, 1, 5));
        assert!(!cpu.bound && !cpu.background_efficiency);
    }

    #[test]
    fn malformed_descriptions_are_refused() {
        assert_eq!(entries(&[], 0), Some(Vec::new()));
        assert_eq!(entries(&[0u8; 12], 0), None);
        let mut short = core(1, 0, 1);
        short[4..8].copy_from_slice(&64u32.to_le_bytes());
        assert_eq!(entries(&short, 0), None);
        let mut two_groups = core(1, 0, 1);
        two_groups[30..32].copy_from_slice(&2u16.to_le_bytes());
        assert_eq!(core_entries(&entries(&two_groups, 0).unwrap()), None);
        assert_eq!(layout(&[], &[], 0, Placement::DEFAULT), None);
    }
}
