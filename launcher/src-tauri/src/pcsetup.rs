//! PC Setup: checks of the PC that the usual crashes and slowdowns come from
//! (pagefile, NVIDIA shader heap profile, GPU choice, hardware scheduling,
//! driver, game files, remappers and overlays, RAM and disk, rendering
//! threads for the CPU, a laptop's power source and power mode), each with
//! its fix where one can be applied from here, and the import of saves from
//! a LarpCity install.
//!
//! The graphics preset by VRAM ([`recommended_preset`]) and the rendering
//! threads for the CPU ([`hardware::render_threads`]) are decided here but
//! applied by the frontend, which owns the launcher config and settings.ini;
//! the power row's fix, like the GPU and driver rows', is a link the frontend
//! opens.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::{
    config::Config,
    hardware::{self, Adapter, CpuLayout, GpuOrder, NVIDIA},
    process::command,
};

include!(concat!(env!("OUT_DIR"), "/shipped_shaders.rs"));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Ok,
    Warn,
    Bad,
    Info,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub id: &'static str,
    pub title: &'static str,
    pub status: Status,
    pub detail: String,
    /// Label of the button that fixes it, when it can be fixed from here.
    pub fix: Option<&'static str>,
    /// The fix asks for administrator rights (one UAC prompt).
    pub admin: bool,
    /// The fix takes effect after a restart of Windows.
    pub reboot: bool,
}

impl Check {
    fn new(id: &'static str, title: &'static str, status: Status, detail: impl Into<String>) -> Self {
        Self { id, title, status, detail: detail.into(), fix: None, admin: false, reboot: false }
    }
    fn fix(mut self, label: &'static str, admin: bool, reboot: bool) -> Self {
        if self.status != Status::Ok {
            self.fix = Some(label);
            self.admin = admin;
            self.reboot = reboot;
        }
        self
    }
}

/// Recommended console profile and texture detail for a card with
/// `vram_gb` GB: Series S up to 10 GB, textures two levels down up to 6 GB
/// (suggested, never forced: the Setup tab applies it on request).
pub fn recommended_preset(vram_gb: f64) -> Option<(&'static str, &'static str)> {
    if vram_gb <= 0.0 {
        None
    } else if vram_gb < 7.0 {
        Some(("series-s", "2 levels down"))
    } else if vram_gb < 11.0 {
        Some(("series-s", "default"))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Small Windows readers, through the tools every Windows has (reg, tasklist).
// ---------------------------------------------------------------------------

fn run(program: &str, args: &[&str]) -> Option<String> {
    let out = command(program).args(args).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The data of value `name` under `key` as `reg query` prints it.
fn reg_value(key: &str, name: &str) -> Option<String> {
    let text = run("reg.exe", &["query", key, "/v", name])?;
    parse_reg_value(&text, name)
}

fn parse_reg_value(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let line = line.trim();
        let rest = line.strip_prefix(name)?;
        let rest = rest.trim_start();
        let (_kind, data) = rest.split_once(char::is_whitespace)?;
        Some(data.trim().to_owned())
    })
}

/// Lower-case image names of the running processes.
fn processes() -> Vec<String> {
    run("tasklist.exe", &["/FO", "CSV", "/NH"])
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.trim().strip_prefix('"')?.split('"').next().map(str::to_ascii_lowercase))
        .collect()
}

/// Runs `script` in an elevated PowerShell (one UAC prompt) and waits for it.
/// A declined prompt (Start-Process fails, no process) exits 1223
/// (ERROR_CANCELLED), not `exit $null`, which is 0.
fn elevated_powershell(script: &str) -> Result<()> {
    let inner = script.replace('\'', "''");
    let outer = format!(
        "try {{ $p = Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -Wait -PassThru -ErrorAction Stop -ArgumentList '-NoProfile','-NonInteractive','-Command','{inner}' }} catch {{ exit 1223 }}; if (-not $p) {{ exit 1223 }}; exit $p.ExitCode"
    );
    let status = command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &outer])
        .status()
        .context("Starting PowerShell")?;
    if !status.success() {
        bail!("The change was not made (administrator approval canceled or failed).");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Hardware facts
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct Facts {
    gpu: String,
    vendor: u32,
    vram_gb: f64,
    /// NVIDIA's driver version (e.g. 572.16), from the user-mode driver version.
    nvidia_driver: Option<(u32, u32)>,
    /// GPUs a game can run on ([`hardware::adapters`]).
    adapters: usize,
    ram_gb: f64,
    /// The CPU's cores by class.
    cpu: Option<CpuLayout>,
}

fn facts() -> Facts {
    let mut facts = Facts::default();
    let adapters = hardware::adapters(GpuOrder::HighPerformance).unwrap_or_default();
    facts.adapters = adapters.len();
    if let Some(gpu) = adapters.first() {
        facts.gpu = gpu.name.clone();
        facts.vendor = gpu.vendor;
        facts.vram_gb = gpu.dedicated_memory as f64 / (1u64 << 30) as f64;
        facts.nvidia_driver = gpu.driver_version.map(nvidia_version);
    }
    facts.ram_gb = ram_gb();
    facts.cpu = hardware::cpu_layout();
    facts
}

#[cfg(windows)]
fn ram_gb() -> f64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut memory = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: Windows fills the sized structure.
    if unsafe { GlobalMemoryStatusEx(&mut memory) }.is_ok() {
        memory.ullTotalPhys as f64 / (1u64 << 30) as f64
    } else {
        0.0
    }
}

#[cfg(not(windows))]
fn ram_gb() -> f64 {
    0.0
}

/// NVIDIA's version from the user-mode driver version `a.b.c.d` (e.g.
/// 32.0.15.7216 → 572.16): the last digit of `c` and the four of `d`.
fn nvidia_version(umd: u64) -> (u32, u32) {
    let c = ((umd >> 16) & 0xffff) as u32;
    let d = (umd & 0xffff) as u32;
    let joined = (c % 10) * 10000 + d;
    (joined / 100, joined % 100)
}

/// The oldest NVIDIA driver the Setup tab is happy with.
const MIN_NVIDIA_DRIVER: (u32, u32) = (572, 16);

// ---------------------------------------------------------------------------
// Checks
// ---------------------------------------------------------------------------

const MEMORY_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management";
#[cfg(windows)]
const GPU_PREFS_SUBKEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";

/// How the pagefile is set, from the `PagingFiles` value.
#[derive(Debug, PartialEq)]
enum Pagefile {
    None,
    /// System managed (on some drive, or on all of them).
    Managed,
    /// Combined configured maximum of distinct fixed pagefiles in MB.
    Custom(u64),
}

// Parse sizes from the right so spaces in the path do not affect its identity.
fn fixed_pagefile(entry: &str) -> Option<(&str, u64)> {
    let entry = entry.trim_start_matches(r"\??\");
    if entry.starts_with('?') {
        return None;
    }
    let (prefix, maximum) = entry.rsplit_once(char::is_whitespace)?;
    let maximum = maximum.parse::<u64>().ok()?;
    let prefix = prefix.trim_end();
    let (path, initial) = prefix
        .rsplit_once(char::is_whitespace)
        .and_then(|(path, size)| size.parse::<u64>().ok().map(|n| (path.trim_end(), n)))
        .unwrap_or((prefix, 0));
    (initial != 0 || maximum != 0).then_some((path, maximum))
}

fn parse_pagefile(data: &str) -> Pagefile {
    let mut limits = std::collections::BTreeMap::new();
    for entry in data.split("\\0").map(str::trim).filter(|e| !e.is_empty()) {
        let Some((path, maximum)) = fixed_pagefile(entry) else {
            return Pagefile::Managed;
        };
        let limit = limits.entry(path.to_ascii_lowercase()).or_insert(0);
        *limit = maximum.max(*limit);
    }
    if limits.is_empty() {
        Pagefile::None
    } else {
        Pagefile::Custom(limits.into_values().fold(0, u64::saturating_add))
    }
}

fn extract_drive(entry: &str) -> Option<String> {
    let trimmed = entry.trim().trim_start_matches(r"\??\");
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        Some(format!("{}:", (bytes[0] as char).to_ascii_uppercase()))
    } else {
        None
    }
}

/// Drives that have a system-managed pagefile according to `PagingFiles` (and
/// `ExistingPageFiles` when `PagingFiles` uses `?:\pagefile.sys`), falling back
/// to `sys_drive` when no explicit drive letter is present (#236).
fn managed_pagefile_drives(paging_files: &str, existing: Option<&str>, sys_drive: &str) -> Vec<String> {
    let mut drives = Vec::new();
    let mut saw_auto = false;
    for entry in paging_files.split("\\0").map(str::trim).filter(|e| !e.is_empty()) {
        if fixed_pagefile(entry).is_some() {
            continue;
        }
        if entry.trim_start_matches(r"\??\").starts_with('?') {
            saw_auto = true;
        } else if let Some(d) = extract_drive(entry)
            && !drives.contains(&d)
        {
            drives.push(d);
        }
    }
    if saw_auto
        && let Some(existing) = existing
    {
        for entry in existing.split("\\0").map(str::trim).filter(|e| !e.is_empty()) {
            if let Some(d) = extract_drive(entry)
                && !drives.contains(&d)
            {
                drives.push(d);
            }
        }
    }
    if drives.is_empty() {
        drives.push(extract_drive(sys_drive).unwrap_or_else(|| "C:".to_owned()));
    }
    drives
}

fn check_pagefile(facts: &Facts) -> Check {
    let title = "Windows pagefile";
    let raw = reg_value(MEMORY_KEY, "PagingFiles");
    let state = raw.as_deref().map(parse_pagefile);
    let ram_mb = (facts.ram_gb.max(0.0) * 1024.0) as u64;
    let min_commit_mb: u64 = 36 * 1024;
    let wanted_mb = min_commit_mb.saturating_sub(ram_mb).max(16 * 1024);
    let sys_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    match state {
        Some(Pagefile::Managed) => {
            let existing = reg_value(MEMORY_KEY, "ExistingPageFiles");
            let drives = managed_pagefile_drives(raw.as_deref().unwrap_or(""), existing.as_deref(), &sys_drive);
            let best = drives
                .iter()
                .filter_map(|d| free_gb(Path::new(&format!("{d}\\"))).map(|free| (d.as_str(), free)))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((drive, free)) = best
                && free < 20.0
            {
                Check::new(
                    "pagefile",
                    title,
                    Status::Warn,
                    format!(
                        "System managed, but only {free:.1} GB free on {drive} — Windows needs ~20 GB free to grow the pagefile or the game can crash with os error 1455."
                    ),
                )
            } else {
                Check::new("pagefile", title, Status::Ok, "System managed: Windows grows it when the game needs more memory.")
            }
        }
        Some(Pagefile::Custom(mb)) if mb >= wanted_mb => {
            Check::new("pagefile", title, Status::Ok, format!("Custom, up to {} GB.", mb / 1024))
        }
        Some(Pagefile::Custom(mb)) => Check::new(
            "pagefile",
            title,
            Status::Bad,
            format!(
                "Custom and small (up to {} GB; commit limit ~{} GB). The game and shader compiler can crash with os error 1455 / 0xC0000409 when commit runs out.",
                mb / 1024,
                (ram_mb + mb) / 1024
            ),
        )
        .fix("Set to System Managed", true, true),
        Some(Pagefile::None) => Check::new("pagefile", title, Status::Bad, "Turned off. The game needs one: crashes with os error 1455 are likely.")
            .fix("Set to System Managed", true, true),
        None => Check::new("pagefile", title, Status::Info, "Could not be read."),
    }
}

fn check_gpu(facts: &Facts) -> Check {
    let title = "Graphics card";
    if facts.gpu.is_empty() {
        return Check::new("gpu", title, Status::Info, "Could not be read.");
    }
    let vram = format!("{} · {:.0} GB VRAM", facts.gpu, facts.vram_gb);
    match facts.vendor {
        0x10de => Check::new("gpu", title, Status::Ok, vram),
        0x1002 => Check::new(
            "gpu",
            title,
            Status::Warn,
            format!("{vram}. VODKA is tuned and tested on NVIDIA only; AMD cards often crash in the shader compiler. LarpCity has a separate AMD build."),
        )
        .fix("Open LarpCity releases", false, false),
        _ => Check::new("gpu", title, Status::Warn, format!("{vram}. VODKA is tuned and tested on NVIDIA only.")),
    }
}

fn check_driver(facts: &Facts) -> Option<Check> {
    let (major, minor) = facts.nvidia_driver?;
    let title = "NVIDIA driver";
    let detail = format!("Version {major}.{minor:02}.");
    Some(if (major, minor) >= MIN_NVIDIA_DRIVER {
        Check::new("driver", title, Status::Ok, detail)
    } else {
        Check::new(
            "driver",
            title,
            Status::Warn,
            format!("{detail} Older than {}.{:02}: update for DLSS 4 / Frame Generation and fewer driver resets.", MIN_NVIDIA_DRIVER.0, MIN_NVIDIA_DRIVER.1),
        )
        .fix("Get the latest driver", false, false)
    })
}

fn check_preset(facts: &Facts, console: &str, texture: &str) -> Option<Check> {
    let (want_console, want_texture) = recommended_preset(facts.vram_gb)?;
    let title = "Settings for your VRAM";
    let ok = console == want_console && (want_texture == "default" || texture == want_texture);
    let wanted = if want_texture == "default" {
        "Series S".to_owned()
    } else {
        "Series S and Texture Detail −2 levels (fixes textures staying black or blurry on 6 GB cards)".to_owned()
    };
    Some(if ok {
        Check::new("preset", title, Status::Ok, format!("Matches the recommendation for {:.0} GB: {wanted}.", facts.vram_gb))
    } else {
        Check::new("preset", title, Status::Warn, format!("Recommended for {:.0} GB: {wanted}.", facts.vram_gb))
            .fix("Apply recommended", false, false)
    })
}

/// The CPU as the runtime places the game on it, and rendering threads for
/// the processors the game's threads run on ([`hardware::render_threads`]).
/// Suggested, never forced: only a count above the suggestion is pointed
/// out (as Info, applied from this row alone, never by "Apply all"), and a
/// lower one is the user's.
fn check_cpu(cpu: Option<CpuLayout>, workers: u8) -> Option<Check> {
    let cpu = cpu?;
    let title = "Rendering threads for your CPU";
    if cpu.hybrid() && cpu.efficiency_only {
        return Some(Check::new(
            "cpu",
            title,
            Status::Warn,
            "The launcher may only use the E-cores (a processor affinity rule from Task Manager, Process Lasso or a shortcut), and the game inherits that: remove the rule and start the launcher again.",
        ));
    }
    let (p, threads, e) = (cpu.performance_cores, cpu.performance_threads, cpu.efficiency_cores);
    let layout = if !cpu.hybrid() {
        if cpu.bound && cpu.equal_caches {
            format!("{p} cores ({threads} threads): the game runs on the {} threads under one of its L3 caches.", cpu.game_threads)
        } else if cpu.bound {
            format!("{p} cores ({threads} threads): the game runs on the {} threads under the largest L3 cache.", cpu.game_threads)
        } else {
            format!("{p} cores ({threads} threads).")
        }
    } else if !cpu.performance_only {
        format!("{p} P-cores ({threads} threads) and {e} E-cores: the game runs on all of them.")
    } else if cpu.background_efficiency {
        format!("{p} P-cores ({threads} threads) and {e} E-cores: the game runs on the P-cores, background work on the E-cores.")
    } else {
        format!("{p} P-cores ({threads} threads) and {e} E-cores: the game runs on the P-cores.")
    };
    let want = hardware::render_threads(cpu.game_threads);
    let workers = u32::from(workers);
    Some(if workers > want {
        Check::new("cpu", title, Status::Info, format!("{layout} Recommended: {want} rendering threads (now {workers})."))
            .fix("Apply recommended", false, false)
    } else if workers == want {
        Check::new("cpu", title, Status::Ok, format!("{layout} {want} rendering threads, as recommended."))
    } else {
        Check::new("cpu", title, Status::Ok, format!("{layout} {workers} rendering threads."))
    })
}

fn check_nvprofile(facts: &Facts, exe: &Path, root: &Path) -> Option<Check> {
    if facts.vendor != 0x10de || !exe.is_file() {
        return None;
    }
    let title = "NVIDIA shader cache profile";
    let code = command(exe).current_dir(root).arg("nvprofile").status().ok()?.code();
    Some(match code {
        Some(0) => Check::new("nvprofile", title, Status::Ok, "The driver's shader heap is raised for vodka.exe (fewer 0x887A0005 device resets)."),
        Some(2) => Check::new("nvprofile", title, Status::Warn, "The driver's shader heap is at its default 512 MB: 8 GB cards can hit 0x887A0005 device resets.")
            .fix("Apply NVIDIA profile", true, false),
        _ => Check::new("nvprofile", title, Status::Info, "Could not be checked."),
    })
}

/// The REG_SZ `name` under `subkey` of `root`, `None` where it is not set.
/// Value names are passed as UTF-16, so Windows matches them case-insensitively
/// without a round trip through the console code page.
#[cfg(windows)]
fn reg_sz(
    root: windows::Win32::System::Registry::HKEY,
    subkey: &str,
    name: &std::ffi::OsStr,
) -> Result<Option<String>> {
    use windows::Win32::{
        Foundation::ERROR_FILE_NOT_FOUND,
        System::Registry::{RRF_RT_REG_SZ, RegGetValueW},
    };
    use windows::core::HSTRING;

    let key = HSTRING::from(subkey);
    let name = HSTRING::from(name);
    let mut size = 0u32;
    // SAFETY: both names are NUL-terminated. No data buffer on the size query.
    let status = unsafe { RegGetValueW(root, &key, &name, RRF_RT_REG_SZ, None, None, Some(&mut size)) };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    status.ok()?;
    // Allow room for Windows to terminate a stored string missing its final NUL.
    let mut data = vec![0u16; (size as usize).div_ceil(2) + 1];
    size = u32::try_from(std::mem::size_of_val(data.as_slice()))?;
    // SAFETY: size is the writable byte capacity of the UTF-16 buffer.
    unsafe {
        RegGetValueW(root, &key, &name, RRF_RT_REG_SZ, None, Some(data.as_mut_ptr().cast()), Some(&mut size)).ok()?;
    }
    data.truncate(size as usize / 2);
    Ok(Some(String::from_utf16(&data)?.trim_end_matches('\0').to_owned()))
}

/// The value name Windows looks vodka.exe's graphics settings up by: its
/// image path as CreateProcess makes it from the configured one (`/` as `\`,
/// `.` and `..` resolved: GetFullPathNameW). Not a canonical path: that
/// resolves links and subst drives and starts with `\\?\`.
fn gpu_pref_name(exe: &Path) -> PathBuf {
    std::path::absolute(exe).unwrap_or_else(|_| exe.to_owned())
}

/// vodka.exe's stored graphics settings (Settings → System → Display →
/// Graphics), empty where it has none.
#[cfg(windows)]
fn gpu_pref_value(exe: &Path) -> Result<String> {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;

    Ok(reg_sz(HKEY_CURRENT_USER, GPU_PREFS_SUBKEY, gpu_pref_name(exe).as_os_str())?.unwrap_or_default())
}

#[cfg(not(windows))]
fn gpu_pref_value(_exe: &Path) -> Result<String> {
    bail!("GPU preferences are a Windows setting.")
}

fn gpu_preference(field: &str) -> Option<&str> {
    let (key, value) = field.split_once('=')?;
    key.trim().eq_ignore_ascii_case("GpuPreference").then(|| value.trim())
}

// The same REG_SZ can contain other graphics settings for this executable.
#[cfg(any(windows, test))]
fn high_performance_value(current: &str) -> String {
    let mut value = String::from("GpuPreference=2;");
    for field in current.split(';') {
        if !field.trim().is_empty() && gpu_preference(field).is_none() {
            value.push_str(field);
            value.push(';');
        }
    }
    value
}

#[cfg(windows)]
fn set_gpu_pref_high(exe: &Path) -> Result<()> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    use windows::core::HSTRING;

    let value = high_performance_value(&gpu_pref_value(exe)?);
    let data: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let size = u32::try_from(std::mem::size_of_val(data.as_slice()))?;
    // SAFETY: names and REG_SZ are NUL-terminated, and size includes the terminator.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(GPU_PREFS_SUBKEY),
            &HSTRING::from(gpu_pref_name(exe).as_os_str()),
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            size,
        )
        .ok()?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn set_gpu_pref_high(_exe: &Path) -> Result<()> {
    bail!("GPU preferences are a Windows setting.")
}

fn check_gpu_preference(facts: &Facts, exe: &Path) -> Option<Check> {
    if facts.adapters < 2 || !exe.is_file() {
        return None;
    }
    Some(gpu_pref_check(gpu_pref_value(exe).as_deref().ok()))
}

fn gpu_pref_check(value: Option<&str>) -> Check {
    let title = "GPU used by vodka.exe";
    let Some(value) = value else {
        return Check::new("gpupref", title, Status::Info, "Could not be checked.");
    };
    if value.split(';').find_map(gpu_preference) == Some("2") {
        Check::new("gpupref", title, Status::Ok, "Set to High performance.")
    } else {
        Check::new(
            "gpupref",
            title,
            Status::Warn,
            "This PC has more than one GPU. Windows may run the game on the integrated one (very slow, or 0xC0000409 crashes).",
        )
        .fix("Use High performance GPU", false, false)
    }
}

/// What [`ensure_gpu_preference`] found or did.
#[derive(Debug, PartialEq)]
pub(crate) enum GpuPreference {
    /// Not an NVIDIA PC with an integrated GPU beside it ([`hybrid_nvidia`]),
    /// or no vodka.exe yet.
    NotNeeded,
    AlreadyHigh,
    Set,
    /// A choice made in Windows' graphics settings (its `GpuPreference`
    /// value: 0 Let Windows decide, 1 Power saving), kept.
    Chosen(String),
    Failed(String),
}

/// Whether Windows may run vodka.exe on another GPU than the NVIDIA one
/// unless told otherwise: an Optimus laptop, or a desktop with its
/// integrated GPU on. There is exactly one NVIDIA adapter, Windows' first
/// for performance, and another vendor's adapter is its first for saving
/// power (`high` and `low`: the two orders of [`hardware::adapters`]).
/// Desktops with two NVIDIA cards, AMD and Intel PCs (an Arc beside an
/// Intel iGPU included) and laptops in dGPU-only (MUX) mode are not.
fn hybrid_nvidia(high: &[Adapter], low: &[Adapter]) -> bool {
    let mut nvidia = high.iter().filter(|adapter| adapter.vendor == NVIDIA);
    let (Some(card), None) = (nvidia.next(), nvidia.next()) else {
        return false;
    };
    high.first().is_some_and(|first| first.luid == card.luid)
        && low.first().is_some_and(|first| first.vendor != NVIDIA && first.luid != card.luid)
}

/// What to do with `value`, the stored graphics settings of vodka.exe: set
/// to High performance where Windows has no GPU choice for it, else kept
/// (any `GpuPreference`, `0` "Let Windows decide" included, is a choice made
/// in Windows' graphics settings).
fn gpu_pref_needed(value: &str) -> Result<(), GpuPreference> {
    match value.split(';').find_map(gpu_preference) {
        None => Ok(()),
        Some("2") => Err(GpuPreference::AlreadyHigh),
        Some(other) => Err(GpuPreference::Chosen(other.to_owned())),
    }
}

/// Before the game or shader preparation runs on an NVIDIA PC with an
/// integrated GPU ([`hybrid_nvidia`]): Windows' graphics preference for
/// `exe` set to High performance, where Windows has none for it. The
/// runtime creates its device on Windows' default adapter, which on such a
/// PC can be the integrated GPU (the same fix as the Setup tab's "Use High
/// performance GPU").
pub(crate) fn ensure_gpu_preference(exe: &Path) -> GpuPreference {
    let hybrid = || {
        let high = hardware::adapters(GpuOrder::HighPerformance)?;
        Some(hybrid_nvidia(&high, &hardware::adapters(GpuOrder::MinimumPower)?))
    };
    if !exe.is_file() || hybrid() != Some(true) {
        return GpuPreference::NotNeeded;
    }
    let current = match gpu_pref_value(exe) {
        Ok(value) => value,
        Err(error) => return GpuPreference::Failed(format!("{error:#}")),
    };
    if let Err(found) = gpu_pref_needed(&current) {
        return found;
    }
    match set_gpu_pref_high(exe) {
        Ok(()) => GpuPreference::Set,
        Err(error) => GpuPreference::Failed(format!("{error:#}")),
    }
}

#[cfg(windows)]
fn hw_sch_mode() -> Option<u32> {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;

    let mut data = 0u32;
    let mut size = std::mem::size_of_val(&data) as u32;
    // SAFETY: the requested type and the buffer are both one DWORD.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers"),
            w!("HwSchMode"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut data).cast()),
            Some(&mut size),
        )
    };
    (status.is_ok() && size == 4).then_some(data)
}

#[cfg(not(windows))]
fn hw_sch_mode() -> Option<u32> {
    None
}

fn check_hags(facts: &Facts) -> Option<Check> {
    (facts.vendor == 0x10de).then(|| hags_check(hw_sch_mode()))
}

fn hags_check(mode: Option<u32>) -> Check {
    let title = "Hardware-accelerated GPU scheduling";
    match mode {
        Some(2) => Check::new("hags", title, Status::Ok, "On (needed for DLSS Frame Generation)."),
        Some(1) => Check::new("hags", title, Status::Warn, "Off: DLSS Frame Generation cannot run without it.").fix("Turn on", true, true),
        // A missing override, an unknown mode or a failed read cannot establish Off (#269).
        _ => Check::new("hags", title, Status::Info, "Could not be checked."),
    }
}

/// The power source and Windows' power settings of a PC with a battery.
#[derive(Debug, Default)]
struct Power {
    on_battery: bool,
    /// Energy saver (battery saver) is on.
    saver: bool,
    /// The type of the active power plan (its personality, whatever the
    /// plan is called): [`PLAN_POWER_SAVER`], [`PLAN_HIGH_PERFORMANCE`] or
    /// [`PLAN_BALANCED`].
    plan: Option<u32>,
    /// The power mode (overlay) for plugged-in use, a GUID.
    mode: Option<String>,
    /// Windows 11 (build 22000 and later), whose power modes and Settings
    /// page the row names.
    windows11: bool,
}

/// Windows 11's power modes (Settings → System → Power & battery), which
/// apply to plans of the Balanced type only.
const BEST_PERFORMANCE: &str = "ded574b5-45a0-4f42-8737-46345c09c238";
const BEST_POWER_EFFICIENCY: &str = "961cc777-2547-4f9d-8174-7d86181b8a7a";
/// Power plan types (`powercfg /qh SCHEME_CURRENT SUB_NONE PERSONALITY`).
const PLAN_POWER_SAVER: u32 = 0;
#[cfg(test)]
const PLAN_HIGH_PERFORMANCE: u32 = 1;
const PLAN_BALANCED: u32 = 2;

/// The power source of a PC with a battery (`GetSystemPowerStatus`), its
/// power settings not read; `None` without a battery (a desktop, a UPS's
/// short-term battery included) or when Windows does not know.
#[cfg(windows)]
fn power_source() -> Option<Power> {
    use windows::Win32::System::Power::{
        GetPwrCapabilities, GetSystemPowerStatus, SYSTEM_POWER_CAPABILITIES, SYSTEM_POWER_STATUS,
    };

    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: Windows fills the structure.
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    // 128: no system battery; 255: unknown.
    if status.BatteryFlag == 255 || status.BatteryFlag & 128 != 0 || status.ACLineStatus == 255 {
        return None;
    }
    let mut capabilities = SYSTEM_POWER_CAPABILITIES::default();
    // SAFETY: Windows fills the structure.
    if unsafe { GetPwrCapabilities(&mut capabilities) } && capabilities.BatteriesAreShortTerm {
        return None;
    }
    Some(Power { on_battery: status.ACLineStatus == 0, saver: status.SystemStatusFlag == 1, ..Default::default() })
}

#[cfg(not(windows))]
fn power_source() -> Option<Power> {
    None
}

/// The type of the active power plan (`GUID_POWERSCHEME_PERSONALITY`).
#[cfg(windows)]
fn power_plan() -> Option<u32> {
    use windows::Win32::{
        Foundation::{HLOCAL, LocalFree},
        System::Power::{PowerGetActiveScheme, PowerReadACValueIndex},
    };
    use windows::core::GUID;

    const NO_SUBGROUP: GUID = GUID::from_u128(0xfea3413e_7e05_4911_9a71_700331f1c294);
    const PERSONALITY: GUID = GUID::from_u128(0x245d8541_3943_4422_b025_13a784f679b7);
    let mut scheme: *mut GUID = std::ptr::null_mut();
    // SAFETY: Windows allocates the active plan's GUID, read before LocalFree
    // releases it.
    unsafe {
        PowerGetActiveScheme(None, &mut scheme).ok().ok()?;
        if scheme.is_null() {
            return None;
        }
        let mut plan = 0u32;
        let read = PowerReadACValueIndex(
            None,
            Some(scheme.cast_const()),
            Some(std::ptr::from_ref(&NO_SUBGROUP)),
            Some(std::ptr::from_ref(&PERSONALITY)),
            &mut plan,
        );
        let _ = LocalFree(Some(HLOCAL(scheme.cast())));
        read.ok().ok().map(|()| plan)
    }
}

/// The PC's power state, with its plan and plugged-in power mode.
fn power() -> Option<Power> {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut power = power_source()?;
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

        if !power.on_battery {
            power.plan = power_plan();
            power.mode = reg_sz(
                HKEY_LOCAL_MACHINE,
                r"SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes",
                std::ffi::OsStr::new("ActiveOverlayAcPowerScheme"),
            )
            .ok()
            .flatten();
            power.windows11 = hardware::windows_build().is_some_and(|build| build >= 22000);
        }
    }
    Some(power)
}

/// Whether the PC runs on its battery now (a laptop unplugged).
pub(crate) fn on_battery() -> bool {
    power_source().is_some_and(|power| power.on_battery)
}

fn power_check(power: Option<Power>) -> Option<Check> {
    let power = power?;
    let title = "Laptop power";
    let settings = |check: Check| check.fix("Open power settings", false, false);
    let mode = power.mode.as_deref().map(str::to_ascii_lowercase);
    Some(if power.on_battery {
        Check::new(
            "power",
            title,
            Status::Warn,
            "On battery: Windows and the graphics driver hold the CPU and GPU back. Plug in the charger while playing.",
        )
    } else if power.saver {
        settings(Check::new(
            "power",
            title,
            Status::Warn,
            "Energy saver is on: it slows the CPU and GPU down. Turn it off while playing.",
        ))
    } else if power.plan == Some(PLAN_POWER_SAVER) {
        Check::new(
            "power",
            title,
            Status::Warn,
            "Windows' Power saver power plan is on: it holds the CPU and GPU back. Choose another power plan while playing.",
        )
    } else if !power.windows11 || power.plan != Some(PLAN_BALANCED) {
        // Power modes belong to Windows 11's Balanced plans; another plan
        // (High performance, a vendor's own) sets them itself.
        Check::new("power", title, Status::Ok, "Plugged in.")
    } else if mode.as_deref() == Some(BEST_POWER_EFFICIENCY) {
        settings(Check::new(
            "power",
            title,
            Status::Warn,
            "Power mode is Best Power Efficiency: it holds the CPU and GPU back. Choose Best Performance in Settings → System → Power & battery.",
        ))
    } else if mode.as_deref() == Some(BEST_PERFORMANCE) {
        Check::new("power", title, Status::Ok, "Plugged in, power mode Best Performance.")
    } else {
        settings(Check::new(
            "power",
            title,
            Status::Info,
            "Plugged in. The Best Performance power mode (Settings → System → Power & battery) lets the CPU hold higher clocks.",
        ))
    })
}

/// Files of the game dump whose absence the title asserts on.
const GAME_FILES: &[(&str, &str)] = &[
    ("appdata0.rpf", "appdata0.rpf next to game_scarlett_master.exe"),
    (r"data\ttdb\graphics\ttdb_graphics.ttpf", r"data\ttdb\graphics\ttdb_graphics.ttpf"),
];

fn check_game_files(game_dir: &Path) -> Check {
    use crate::config::GAME_EXE;
    use std::io::Read;

    let title = "Game files";
    if game_dir.as_os_str().is_empty() {
        return Check::new("gamefiles", title, Status::Info, "Choose the game folder in Settings → Game & Paths first.");
    }
    // Basic DOS header sanity check only. It does not identify supported builds.
    let mut header = [0; 64];
    if fs::File::open(game_dir.join(GAME_EXE)).and_then(|mut f| f.read_exact(&mut header)).is_err()
        || !header.starts_with(b"MZ")
    {
        return Check::new(
            "gamefiles",
            title,
            Status::Bad,
            format!("Could not read a valid header from {GAME_EXE}. Check the game folder and verify the executable."),
        );
    }
    let missing: Vec<&str> = GAME_FILES.iter().filter(|(p, _)| !game_dir.join(p).is_file()).map(|(_, l)| *l).collect();
    if missing.is_empty() {
        Check::new("gamefiles", title, Status::Ok, "The files the game checks at start are there.")
    } else {
        Check::new("gamefiles", title, Status::Bad, format!("Missing: {}. Re-copy your game dump.", missing.join(", ")))
    }
}

/// Summary of files inside `shader-replace/` compared against VODKA's own shipped list.
#[derive(Debug, Default)]
pub struct ShaderPackAudit {
    pub vodka_files: usize,
    /// Shader files and pack markers that are not VODKA's (see [`release_shader_name`]).
    pub foreign_files: Vec<PathBuf>,
    pub foreign_dxil: usize,
    pub has_victory_marker: bool,
    pub is_source_tree: bool,
}

/// Resolves the active `shader-replace` directory the same way `process.rs` does.
pub fn resolve_shader_replace_dir(config: &Config, root: &Path) -> Option<PathBuf> {
    if !config.paths.shader_replace.as_os_str().is_empty() {
        return config.paths.shader_replace.is_dir().then(|| config.paths.shader_replace.clone());
    }
    let source_shaders = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
    [root.join("shader-replace"), source_shaders]
        .into_iter()
        .find(|p| p.is_dir())
}

/// Match the shader filenames packaged by scripts/build-release.ps1.
pub(crate) fn release_shader_name(name: &str) -> bool {
    let mut parts = name.split('.');
    let hash = parts.next().unwrap_or_default();
    hash.len() == 16
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
        && matches!(parts.next(), Some("compute" | "pixel" | "vertex" | "mesh"))
        && matches!(parts.next(), Some("dxil" | "views" | "interface"))
        && parts.next().is_none()
}

/// Audits `dir` for foreign shader-pack files (e.g. Victory/ReVictory or LarpCity packs
/// mixed into VODKA's `shader-replace/`).
pub fn audit_shader_replace(dir: &Path) -> ShaderPackAudit {
    let mut audit = ShaderPackAudit::default();
    let Ok(entries) = fs::read_dir(dir) else {
        return audit;
    };
    let files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    // Dev checkouts pointing directly at `shaders/replace` contain `.hlsl` sources.
    if files.iter().any(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("hlsl"))) {
        audit.is_source_tree = true;
        audit.vodka_files = files.len();
        return audit;
    }
    for path in files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if SHIPPED_SHADERS.binary_search(&lower.as_str()).is_ok() {
            audit.vodka_files += 1;
        } else if lower == ".shader-pack-version" || release_shader_name(&lower) {
            if lower == ".shader-pack-version" {
                audit.has_victory_marker = true;
            }
            if lower.ends_with(".dxil") {
                audit.foreign_dxil += 1;
            }
            audit.foreign_files.push(path);
        }
    }
    audit.foreign_files.sort();
    audit
}

fn check_shader_replace(config: &Config, root: &Path) -> Check {
    let title = "Shader replacements";
    let Some(dir) = resolve_shader_replace_dir(config, root) else {
        return Check::new(
            "shaders",
            title,
            Status::Bad,
            "Missing shader-replace folder next to vodka.exe. Extract the full vodka-win64.zip archive (including shader-replace) into one folder.",
        );
    };
    let audit = audit_shader_replace(&dir);
    if !audit.foreign_files.is_empty() {
        let n = audit.foreign_files.len();
        let detail = if audit.has_victory_marker {
            format!(
                "Found {n} foreign file(s) in shader-replace (Victory / ReVictory shader pack detected via .shader-pack-version). Foreign shader packs use a different layout and cause missing pipelines / a black 3D world."
            )
        } else if audit.foreign_dxil > 0 {
            format!(
                "Found {n} unrecognized file(s) in shader-replace ({} foreign .dxil). Mixing shader packs from other forks (Victory, LarpCity, etc.) causes missing pipelines and a black 3D world.",
                audit.foreign_dxil
            )
        } else {
            format!(
                "Found {n} unrecognized extra file(s) in shader-replace. Clean them so only VODKA's shipped shaders remain."
            )
        };
        let status = if audit.has_victory_marker || audit.foreign_dxil > 0 {
            Status::Bad
        } else {
            Status::Warn
        };
        return Check::new("shaders", title, status, detail).fix("Remove foreign shaders", false, false);
    }
    if audit.vodka_files == 0 && !audit.is_source_tree {
        return Check::new(
            "shaders",
            title,
            Status::Bad,
            "The shader-replace folder has no VODKA shader files. Re-extract shader-replace from vodka-win64.zip.",
        );
    }
    Check::new(
        "shaders",
        title,
        Status::Ok,
        format!("Clean ({} VODKA shader files, no foreign shader packs).", audit.vodka_files),
    )
}

/// Programs that remap controllers (and can swap or double buttons) and
/// overlays that hook the game's presentation.
const REMAPPERS: &[(&str, &str)] = &[
    ("ds4windows.exe", "DS4Windows"),
    ("dsx.exe", "DSX"),
    ("rewasd.exe", "reWASD"),
    ("rewasdengine.exe", "reWASD"),
    ("x360ce.exe", "x360ce"),
    ("joytokey.exe", "JoyToKey"),
    ("antimicrox.exe", "AntiMicroX"),
];
const OVERLAYS: &[(&str, &str)] = &[("rtss.exe", "RivaTuner Statistics Server"), ("msiafterburner.exe", "MSI Afterburner")];

fn running(list: &[(&str, &'static str)], procs: &[String]) -> Vec<&'static str> {
    let mut found: Vec<&'static str> = list.iter().filter(|(exe, _)| procs.iter().any(|p| p == exe)).map(|(_, n)| *n).collect();
    found.dedup();
    found
}

fn check_controllers(procs: &[String]) -> Check {
    let title = "Controller remappers";
    let found = running(REMAPPERS, procs);
    if found.is_empty() {
        Check::new(
            "remappers",
            title,
            Status::Ok,
            "None running. If buttons still feel swapped, turn off Steam Input for VODKA (when added to Steam) and the controller's own remap app (e.g. SCUF).",
        )
    } else {
        Check::new(
            "remappers",
            title,
            Status::Warn,
            format!(
                "{} running: it can swap triggers and bumpers or send each button twice. Close it while playing (VODKA reads Xbox, PlayStation and most pads directly).",
                found.join(", ")
            ),
        )
    }
}

fn check_overlays(procs: &[String]) -> Option<Check> {
    let found = running(OVERLAYS, procs);
    (!found.is_empty()).then(|| {
        Check::new(
            "overlays",
            "Overlays",
            Status::Warn,
            format!("{} running: its overlay can crash Frame Generation or cost frames. Close it if you have problems.", found.join(", ")),
        )
    })
}

fn free_gb(path: &Path) -> Option<f64> {
    hardware::free_bytes(path).map(|bytes| bytes as f64 / (1u64 << 30) as f64)
}

fn check_memory(facts: &Facts, cache_dir: &Path) -> Check {
    let title = "Memory and disk";
    let mut notes = Vec::new();
    let mut status = Status::Ok;
    if facts.ram_gb > 0.0 {
        if facts.ram_gb < 15.0 {
            status = Status::Warn;
            notes.push(format!("{:.0} GB RAM: 16 GB or more is needed; keep the pagefile System Managed and close other apps.", facts.ram_gb));
        } else {
            notes.push(format!("{:.0} GB RAM.", facts.ram_gb));
        }
    }
    if let Some(free) = (!cache_dir.as_os_str().is_empty()).then(|| free_gb(cache_dir)).flatten() {
        if free < 20.0 {
            status = Status::Warn;
            notes.push(format!("Only {free:.0} GB free on the shader cache drive: keep at least 20 GB free."));
        } else {
            notes.push(format!("{free:.0} GB free on the shader cache drive."));
        }
    }
    Check::new("memory", title, status, notes.join(" "))
}

/// Every check, for the launcher's config and the settings it read.
pub fn run_checks(config: &Config, root: &Path, console: &str, texture: &str) -> Vec<Check> {
    let facts = facts();
    let procs = processes();
    let exe = &config.paths.larp_exe;
    let mut checks = vec![check_gpu(&facts)];
    checks.extend(check_driver(&facts));
    checks.extend(check_preset(&facts, console, texture));
    checks.extend(check_cpu(facts.cpu, config.launch.subrender_workers));
    checks.push(check_pagefile(&facts));
    checks.extend(check_nvprofile(&facts, exe, root));
    checks.extend(check_gpu_preference(&facts, exe));
    checks.extend(check_hags(&facts));
    checks.extend(power_check(power()));
    checks.push(check_game_files(&config.paths.game_dir));
    checks.push(check_shader_replace(config, root));
    checks.push(check_controllers(&procs));
    checks.extend(check_overlays(&procs));
    checks.push(check_memory(&facts, &config.paths.cache_dir));
    checks
}

/// Applies the system fix of check `id` (the preset, the rendering threads
/// and the links are the frontend's).
pub fn apply(id: &str, config: &Config, root: &Path) -> Result<String> {
    let exe = &config.paths.larp_exe;
    match id {
        "pagefile" => {
            let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
            elevated_powershell(&format!(
                "Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management' -Name PagingFiles -Type MultiString -Value '{drive}\\pagefile.sys 0 0'"
            ))?;
            Ok("Pagefile set to System Managed. Restart Windows to apply it.".into())
        }
        "hags" => {
            elevated_powershell(
                "Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers' -Name HwSchMode -Type DWord -Value 2",
            )?;
            Ok("Hardware-accelerated GPU scheduling turned on. Restart Windows to apply it.".into())
        }
        "nvprofile" => {
            if crate::process::run_nvprofile_elevated(exe, root) {
                Ok("NVIDIA shader cache profile applied.".into())
            } else {
                bail!("The NVIDIA profile was not applied (administrator approval canceled or failed).")
            }
        }
        "gpupref" => {
            set_gpu_pref_high(exe).context("Windows refused the GPU preference.")?;
            Ok("vodka.exe now runs on the High performance GPU.".into())
        }
        "shaders" => {
            let dir = resolve_shader_replace_dir(config, root)
                .context("Could not find the shader-replace folder to clean.")?;
            let audit = audit_shader_replace(&dir);
            let mut removed = 0usize;
            for file in &audit.foreign_files {
                fs::remove_file(file)
                    .with_context(|| format!("Removing foreign shader file {}", file.display()))?;
                removed += 1;
            }
            if removed == 0 {
                Ok("shader-replace is already clean.".into())
            } else {
                Ok(format!(
                    "Removed {removed} foreign file(s) from shader-replace. Run Prepare Shaders once if needed."
                ))
            }
        }
        other => bail!("Nothing to apply for {other}"),
    }
}

// ---------------------------------------------------------------------------
// Saves from LarpCity
// ---------------------------------------------------------------------------

use crate::save_import::{TITLE, story_slots};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSource {
    /// The `data` folder holding `7952987A\saves`.
    pub data_dir: PathBuf,
    pub label: String,
    /// Story save slots (`SARC*`).
    pub slots: usize,
    /// Newest save, seconds since 1970.
    pub newest: u64,
}

/// LarpCity's data folders: `%LOCALAPPDATA%\larp\data`, the folders its
/// launchers keep beside `larp.exe` under `%LOCALAPPDATA%` (two levels), and
/// `extra` (a folder the user picked). VODKA's own `current` is left out.
pub fn find_saves(current: &Path, extra: Option<&Path>) -> Vec<SaveSource> {
    let mut candidates: Vec<(PathBuf, String)> = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        candidates.push((local.join("larp").join("data"), "LarpCity (AppData)".into()));
        for entry in fs::read_dir(&local).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if !(name.contains("larp") || name.contains("americas") || name.contains("gta")) {
                continue;
            }
            for sub in fs::read_dir(entry.path()).into_iter().flatten().flatten() {
                candidates.push((sub.path().join("data"), entry.file_name().to_string_lossy().into_owned()));
                for deeper in fs::read_dir(sub.path()).into_iter().flatten().flatten() {
                    candidates.push((deeper.path().join("data"), entry.file_name().to_string_lossy().into_owned()));
                }
            }
        }
    }
    if let Some(extra) = extra {
        let label = "Chosen folder".to_owned();
        candidates.push((extra.to_owned(), label.clone()));
        candidates.push((extra.join("data"), label));
    }
    collect_sources(current, candidates)
}

fn collect_sources(current: &Path, candidates: Vec<(PathBuf, String)>) -> Vec<SaveSource> {
    let current = fs::canonicalize(current).unwrap_or_else(|_| current.to_owned());
    let mut found: Vec<SaveSource> = Vec::new();
    for (dir, label) in candidates {
        let saves = dir.join(TITLE).join("saves");
        if !saves.is_dir() {
            continue;
        }
        let canonical = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if canonical == current || found.iter().any(|f| fs::canonicalize(&f.data_dir).ok().as_ref() == Some(&canonical)) {
            continue;
        }
        let (slots, newest) = story_slots(&saves);
        if slots > 0 {
            found.push(SaveSource { data_dir: dir, label, slots, newest });
        }
    }
    found.sort_by(|a, b| b.newest.cmp(&a.newest));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_follow_vram() {
        assert_eq!(recommended_preset(5.9), Some(("series-s", "2 levels down")));
        assert_eq!(recommended_preset(8.0), Some(("series-s", "default")));
        assert_eq!(recommended_preset(10.0), Some(("series-s", "default")));
        assert_eq!(recommended_preset(12.0), None);
        assert_eq!(recommended_preset(0.0), None);
    }

    #[test]
    fn pagefile_values_are_read() {
        assert_eq!(parse_pagefile(r"?:\pagefile.sys"), Pagefile::Managed);
        assert_eq!(parse_pagefile(r"C:\pagefile.sys 0 0"), Pagefile::Managed);
        assert_eq!(parse_pagefile(r"C:\pagefile.sys 16 4096"), Pagefile::Custom(4096));
        assert_eq!(parse_pagefile(r"C:\pagefile.sys 1024 2048\0D:\pagefile.sys 8192 32768"), Pagefile::Custom(34816));
        assert_eq!(parse_pagefile(""), Pagefile::None);
        // Issue #236: configured non-C: managed pagefile drive is respected instead of assuming C:.
        assert_eq!(managed_pagefile_drives(r"g:\pagefile.sys 0 0", None, "C:"), vec!["G:"]);
        assert_eq!(
            managed_pagefile_drives(r"C:\pagefile.sys 1024 2048\0G:\pagefile.sys 0 0", None, "C:"),
            vec!["G:"]
        );
        assert_eq!(
            managed_pagefile_drives(r"?:\pagefile.sys", Some(r"\??\G:\pagefile.sys"), "C:"),
            vec!["G:"]
        );
        assert_eq!(managed_pagefile_drives(r"?:\pagefile.sys", None, "C:"), vec!["C:"]);
    }

    #[test]
    fn fixed_pagefiles_count_each_path_once_and_saturate() {
        assert_eq!(
            parse_pagefile(r"C:\pagefile.sys 2048 12288\0D:\pagefile.sys 2048 12288"),
            Pagefile::Custom(24576)
        );
        assert_eq!(
            parse_pagefile(r"C:\pagefile.sys 16 4096\0\??\c:\PAGEFILE.SYS 16 2048"),
            Pagefile::Custom(4096)
        );
        assert_eq!(
            parse_pagefile(r"D:\Page Files\one.sys 16 4096\0D:\Page Files\two.sys 16 2048"),
            Pagefile::Custom(6144)
        );
        assert_eq!(
            parse_pagefile(r"C:\pagefile.sys 16 18446744073709551615\0D:\pagefile.sys 16 4096"),
            Pagefile::Custom(u64::MAX)
        );
        assert_eq!(parse_pagefile(r"C:\pagefile.sys 16 4096\0D:\pagefile.sys 0 0"), Pagefile::Managed);
    }

    #[test]
    fn reg_query_output_is_parsed() {
        let data = r"C:\pagefile.sys 16 4096\0D:\pagefile.sys 0 0";
        let text = format!("\r\nHKEY_LOCAL_MACHINE\\SYSTEM\\...\r\n    PagingFiles    REG_MULTI_SZ    {data}\r\n\r\n");
        assert_eq!(parse_reg_value(&text, "PagingFiles").as_deref(), Some(data));
    }

    #[test]
    fn gpu_preference_matches_whole_fields_and_preserves_other_settings() {
        let current = "AutoHDREnable=1;GpuPreference=1;Other=ゲーム;GpuPreference=1;";
        let updated = high_performance_value(current);
        assert_eq!(updated, "GpuPreference=2;AutoHDREnable=1;Other=ゲーム;");
        assert_eq!(high_performance_value(&updated), updated);
        assert_eq!(high_performance_value(""), "GpuPreference=2;");
        for value in [updated.as_str(), "Other=1;gpupreference=2"] {
            let check = gpu_pref_check(Some(value));
            assert_eq!((check.status, check.fix), (Status::Ok, None));
        }
        for value in ["", current, "GpuPreference=20;", "OtherGpuPreference=2;"] {
            let check = gpu_pref_check(Some(value));
            assert_eq!((check.status, check.fix), (Status::Warn, Some("Use High performance GPU")));
        }
        let unreadable = gpu_pref_check(None);
        assert_eq!((unreadable.status, unreadable.fix), (Status::Info, None));
    }

    #[test]
    fn gpu_preference_is_set_only_where_windows_has_no_choice() {
        assert_eq!(gpu_pref_needed(""), Ok(()));
        assert_eq!(gpu_pref_needed("AutoHDREnable=1;SwapEffectUpgradeEnable=1;"), Ok(()));
        assert_eq!(gpu_pref_needed("AutoHDREnable=1;GpuPreference=2;"), Err(GpuPreference::AlreadyHigh));
        assert_eq!(gpu_pref_needed(" gpupreference = 2 ;"), Err(GpuPreference::AlreadyHigh));
        // "Let Windows decide", "Power saving" and anything else Windows stored are choices.
        assert_eq!(gpu_pref_needed("GpuPreference=0;"), Err(GpuPreference::Chosen("0".into())));
        assert_eq!(gpu_pref_needed("GpuPreference=1;"), Err(GpuPreference::Chosen("1".into())));
        assert_eq!(gpu_pref_needed("GpuPreference=;"), Err(GpuPreference::Chosen(String::new())));
    }

    #[test]
    fn only_nvidia_pcs_with_an_integrated_gpu_get_the_preference() {
        let gpu = |vendor: u32, luid: u32| Adapter { vendor, luid: (luid, 0), ..Default::default() };
        let (rtx, intel, amd, arc, rtx2) = (gpu(NVIDIA, 1), gpu(0x8086, 2), gpu(0x1002, 3), gpu(0x8086, 4), gpu(NVIDIA, 5));
        let virtual_intel = gpu(0x8086, 6);
        // Optimus laptops (an Intel or AMD iGPU), a virtual display adapter beside them.
        assert!(hybrid_nvidia(&[rtx.clone(), intel.clone()], &[intel.clone(), rtx.clone()]));
        assert!(hybrid_nvidia(&[rtx.clone(), amd.clone()], &[amd.clone(), rtx.clone()]));
        assert!(hybrid_nvidia(
            &[rtx.clone(), intel.clone(), virtual_intel.clone()],
            &[intel.clone(), virtual_intel, rtx.clone()]
        ));
        // NVIDIA only (a desktop, a laptop in dGPU mode), two NVIDIA cards,
        // no NVIDIA card, or NVIDIA not Windows' first for performance.
        assert!(!hybrid_nvidia(&[rtx.clone()], &[rtx.clone()]));
        assert!(!hybrid_nvidia(&[rtx.clone(), rtx2.clone(), intel.clone()], &[intel.clone(), rtx.clone(), rtx2]));
        assert!(!hybrid_nvidia(&[amd.clone(), intel.clone()], &[intel.clone(), amd.clone()]));
        assert!(!hybrid_nvidia(&[arc.clone(), intel.clone()], &[intel.clone(), arc.clone()]));
        assert!(!hybrid_nvidia(&[arc, rtx.clone(), intel.clone()], &[intel.clone(), rtx.clone()]));
        assert!(!hybrid_nvidia(&[rtx.clone(), intel.clone()], &[]));
    }

    #[cfg(windows)]
    #[test]
    fn the_preference_is_stored_under_the_path_windows_runs() {
        assert_eq!(
            gpu_pref_name(Path::new("C:/Games/VODKA/./bin/../vodka.exe")),
            PathBuf::from(r"C:\Games\VODKA\vodka.exe")
        );
        assert_eq!(gpu_pref_name(Path::new(r"C:\Games\vodka.exe")), PathBuf::from(r"C:\Games\vodka.exe"));
    }

    #[test]
    fn cpu_row_suggests_fewer_rendering_threads_only() {
        let hybrid = CpuLayout {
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
        };
        let check = check_cpu(Some(hybrid), 8).unwrap();
        assert_eq!((check.status, check.fix), (Status::Info, Some("Apply recommended")));
        assert_eq!(
            check.detail,
            "4 P-cores (8 threads) and 4 E-cores: the game runs on the P-cores, background work on the E-cores. Recommended: 6 rendering threads (now 8)."
        );
        let ok = check_cpu(Some(hybrid), 6).unwrap();
        assert_eq!((ok.status, ok.fix), (Status::Ok, None));
        assert!(ok.detail.ends_with(" 6 rendering threads, as recommended."), "{}", ok.detail);
        // Fewer than suggested is the user's choice.
        let fewer = check_cpu(Some(hybrid), 5).unwrap();
        assert_eq!((fewer.status, fewer.fix), (Status::Ok, None));
        assert!(fewer.detail.ends_with(" 5 rendering threads."), "{}", fewer.detail);
        // Background work is not moved to the E-cores (LARP_BG_ECORES=0, or fewer than four
        // E-cores or four P-core threads): it runs on every processor the game may use.
        let kept = CpuLayout { background_efficiency: false, ..hybrid };
        assert!(check_cpu(Some(kept), 6).unwrap().detail.starts_with(
            "4 P-cores (8 threads) and 4 E-cores: the game runs on the P-cores. "
        ));
        // LARP_CORES=free: the game on every core.
        let free = CpuLayout { game_threads: 12, bound: false, performance_only: false, background_efficiency: false, ..hybrid };
        let check = check_cpu(Some(free), 8).unwrap();
        assert_eq!(
            (check.status, check.detail.as_str()),
            (Status::Ok, "4 P-cores (8 threads) and 4 E-cores: the game runs on all of them. 8 rendering threads, as recommended.")
        );
        // An affinity rule that leaves only the E-cores.
        let e_only = CpuLayout { game_threads: 4, bound: false, performance_only: false, background_efficiency: false, efficiency_only: true, ..hybrid };
        let check = check_cpu(Some(e_only), 8).unwrap();
        assert_eq!((check.status, check.fix), (Status::Warn, None));
        assert!(check.detail.starts_with("The launcher may only use the E-cores"), "{}", check.detail);
        let six = CpuLayout { performance_cores: 6, performance_threads: 12, game_threads: 12, performance_only: true, ..Default::default() };
        let check = check_cpu(Some(six), 8).unwrap();
        assert_eq!((check.status, check.detail.as_str()), (Status::Ok, "6 cores (12 threads). 8 rendering threads, as recommended."));
        // The cores under the larger L3 of two (a single-class Strix Point).
        let strix = CpuLayout { performance_cores: 12, performance_threads: 24, game_threads: 8, bound: true, performance_only: true, ..Default::default() };
        assert_eq!(
            check_cpu(Some(strix), 8).unwrap().detail,
            "12 cores (24 threads): the game runs on the 8 threads under the largest L3 cache. Recommended: 6 rendering threads (now 8)."
        );
        // One of two equal L3 caches (a Ryzen 9 7950X): the first, which alone has the console's processors.
        let ryzen = CpuLayout { performance_cores: 16, performance_threads: 32, game_threads: 16, bound: true, equal_caches: true, performance_only: true, ..Default::default() };
        assert_eq!(
            check_cpu(Some(ryzen), 8).unwrap().detail,
            "16 cores (32 threads): the game runs on the 16 threads under one of its L3 caches. 8 rendering threads, as recommended."
        );
        assert!(check_cpu(None, 8).is_none());
    }

    #[test]
    fn power_row_is_only_for_laptops() {
        assert!(power_check(None).is_none());
        let battery = power_check(Some(Power { on_battery: true, ..Default::default() })).unwrap();
        assert_eq!((battery.status, battery.fix), (Status::Warn, None));
        let saver = power_check(Some(Power { saver: true, ..Default::default() })).unwrap();
        assert!(saver.detail.starts_with("Energy saver"), "{}", saver.detail);
        assert_eq!(saver.fix, Some("Open power settings"));
        let balanced = |mode: &str| Power { mode: Some(mode.into()), plan: Some(PLAN_BALANCED), windows11: true, ..Default::default() };
        let status = |power: Power| power_check(Some(power)).unwrap().status;
        assert_eq!(status(balanced(BEST_PERFORMANCE)), Status::Ok);
        assert_eq!(status(balanced(&BEST_PERFORMANCE.to_ascii_uppercase())), Status::Ok);
        assert_eq!(status(balanced(BEST_POWER_EFFICIENCY)), Status::Warn);
        let nudge = power_check(Some(balanced("00000000-0000-0000-0000-000000000000"))).unwrap();
        assert_eq!((nudge.status, nudge.fix), (Status::Info, Some("Open power settings")));
        // Another plan sets the power mode itself; Windows 10 names it otherwise.
        let high = Power { plan: Some(PLAN_HIGH_PERFORMANCE), ..balanced(BEST_POWER_EFFICIENCY) };
        assert_eq!(power_check(Some(high)).unwrap().detail, "Plugged in.");
        let windows10 = Power { windows11: false, ..balanced(BEST_POWER_EFFICIENCY) };
        assert_eq!(status(windows10), Status::Ok);
        assert_eq!(status(Power { plan: None, ..balanced(BEST_POWER_EFFICIENCY) }), Status::Ok);
        let saver_plan = power_check(Some(Power { plan: Some(PLAN_POWER_SAVER), ..balanced(BEST_PERFORMANCE) })).unwrap();
        assert_eq!((saver_plan.status, saver_plan.fix), (Status::Warn, None));
    }

    #[test]
    fn only_explicitly_disabled_hags_offers_an_admin_fix() {
        let on = hags_check(Some(2));
        assert_eq!((on.status, on.fix), (Status::Ok, None));
        let off = hags_check(Some(1));
        assert_eq!((off.status, off.fix), (Status::Warn, Some("Turn on")));
        assert!(off.admin && off.reboot);
        for mode in [None, Some(0), Some(3)] {
            let unknown = hags_check(mode);
            assert_eq!((unknown.status, unknown.fix), (Status::Info, None));
            assert!(!unknown.admin && !unknown.reboot);
        }
    }

    #[test]
    fn game_files_require_a_readable_dos_header_and_the_startup_files() {
        assert_eq!(check_game_files(Path::new("")).status, Status::Info);
        let temp = tempfile::tempdir().unwrap();
        for (relative, _) in GAME_FILES {
            let file = temp.path().join(relative);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"fixture").unwrap();
        }
        let exe = temp.path().join(crate::config::GAME_EXE);
        assert_eq!(check_game_files(temp.path()).status, Status::Bad);
        for invalid in [b"".as_slice(), b"MZ", &[0; 64]] {
            fs::write(&exe, invalid).unwrap();
            assert_eq!(check_game_files(temp.path()).status, Status::Bad);
        }
        let mut header = [0; 64];
        header[..2].copy_from_slice(b"MZ");
        fs::write(exe, header).unwrap();
        assert_eq!(check_game_files(temp.path()).status, Status::Ok);
        fs::remove_file(temp.path().join(GAME_FILES[0].0)).unwrap();
        let missing = check_game_files(temp.path());
        assert_eq!(missing.status, Status::Bad);
        assert!(missing.detail.contains(GAME_FILES[0].1));
    }

    #[test]
    fn nvidia_versions_come_from_the_umd_version() {
        // 32.0.15.7216
        let umd = (32u64 << 48) | (15 << 16) | 7216;
        assert_eq!(nvidia_version(umd), (572, 16));
        // 32.0.16.2147 → 621.47
        assert_eq!(nvidia_version((32u64 << 48) | (16 << 16) | 2147), (621, 47));
    }

    #[test]
    fn saves_import_keeps_a_backup() {
        let temp = tempfile::tempdir().unwrap();
        let larp = temp.path().join("larp").join("data");
        let slot = larp.join(TITLE).join("saves").join("0009000000000001").join("t").join("SARC0001~x").join("v1");
        fs::create_dir_all(&slot).unwrap();
        fs::write(slot.join("0"), b"save").unwrap();
        fs::write(slot.join("manifest"), b"fixture").unwrap();
        let vodka = temp.path().join("vodka");
        let own = vodka.join(TITLE).join("saves").join("old");
        fs::create_dir_all(&own).unwrap();

        // Keep the test independent of any real saves under LOCALAPPDATA.
        let found = collect_sources(&vodka, vec![(larp.clone(), "fixture".into())]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].slots, 1);

        let message = crate::save_import::import_saves(&larp, &vodka).unwrap();
        assert!(message.contains("Imported 2"), "{message}");
        assert!(vodka.join(TITLE).join("saves").join("0009000000000001").is_dir());
        let backups = fs::read_dir(vodka.join(TITLE)).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("saves-backup-")).count();
        assert_eq!(backups, 1);
    }

    #[test]
    fn shader_replace_audit_flags_and_removes_foreign_packs() {
        assert!(!SHIPPED_SHADERS.is_empty(), "build.rs should populate SHIPPED_SHADERS");
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("shader-replace");
        fs::create_dir_all(&dir).unwrap();
        let shipped = SHIPPED_SHADERS[0];
        fs::write(dir.join(shipped), b"vodka").unwrap();
        let unrelated = ["vodka.exe", "launcher-config.json", "readme.txt", "custom.dxil", "user.views", "my.interface", "a53a7977fe762268.compute.dxil.bak"];
        for other in unrelated {
            fs::write(dir.join(other), b"keep").unwrap();
        }

        let mut cfg = Config::default();
        cfg.paths.shader_replace = dir.clone();
        let clean = check_shader_replace(&cfg, temp.path());
        assert_eq!(clean.status, Status::Ok);
        assert!(clean.fix.is_none());

        fs::write(dir.join(".shader-pack-version"), b"1").unwrap();
        fs::write(dir.join("a53a7977fe762268.compute.dxil"), b"foreign").unwrap();
        let dirty = check_shader_replace(&cfg, temp.path());
        assert_eq!(dirty.status, Status::Bad);
        assert_eq!(dirty.fix, Some("Remove foreign shaders"));
        assert!(dirty.detail.contains("Victory"), "{}", dirty.detail);

        let msg = apply("shaders", &cfg, temp.path()).unwrap();
        assert!(msg.contains("Removed 2"), "{msg}");
        assert!(dir.join(shipped).is_file(), "VODKA's shipped file must remain");
        assert!(!dir.join(".shader-pack-version").exists());
        assert!(!dir.join("a53a7977fe762268.compute.dxil").exists());
        for other in unrelated {
            assert!(dir.join(other).is_file(), "{other} must remain");
        }

        let after = check_shader_replace(&cfg, temp.path());
        assert_eq!(after.status, Status::Ok);
    }
}
