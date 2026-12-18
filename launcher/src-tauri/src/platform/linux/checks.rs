use crate::{
    config::Config,
    pcsetup::{
        Check, Facts, Status, check_game_files, check_preset, check_shader_replace, cpu_check,
        shaders,
    },
};
use anyhow::{Result, ensure};
use std::{ffi::OsStr, fs, path::Path};

const LINUX_MIN_NVIDIA_MAJOR: u32 = 570;

fn parse_nvidia_module_version(text: &str) -> Option<(u32, u32)> {
    let mut parts = text.trim().split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    Some((major, minor))
}

fn check_driver_in(root: &Path) -> Option<Check> {
    let mut entries: Vec<_> = fs::read_dir(root.join("sys/class/drm"))
        .ok()?
        .flatten()
        .collect();
    entries.sort_by_key(|e| e.file_name());
    let mut found = None;
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name
            .strip_prefix("card")
            .is_some_and(|s| s.parse::<u32>().is_ok())
        {
            continue;
        }
        let device = entry.path().join("device");
        let Ok(uevent) = fs::read_to_string(device.join("uevent")) else {
            continue;
        };
        let field = |key: &str| uevent.lines().find_map(|line| line.strip_prefix(key));
        let Some(pci) = field("PCI_ID=") else {
            continue;
        };
        if !pci
            .split_once(':')
            .is_some_and(|(vendor, _)| vendor.eq_ignore_ascii_case("10DE"))
        {
            continue;
        }
        let driver = field("DRIVER=").unwrap_or("");
        if driver.eq_ignore_ascii_case("nouveau") {
            return Some(Check::new(
                "driver",
                "NVIDIA driver",
                Status::Warn,
                "Open-source nouveau kernel driver is active. Install the proprietary NVIDIA driver for DXR, DLSS and NVAPI.",
            ));
        }
        if driver.eq_ignore_ascii_case("nvidia") {
            let ver = fs::read_to_string(device.join("driver/module/version")).unwrap_or_default();
            let raw = ver.trim();
            if let Some((major, minor)) = parse_nvidia_module_version(raw) {
                let check = if (major, minor) >= (LINUX_MIN_NVIDIA_MAJOR, 0) {
                    Check::new(
                        "driver",
                        "NVIDIA driver",
                        Status::Ok,
                        format!("Version {raw}."),
                    )
                } else {
                    Check::new(
                        "driver",
                        "NVIDIA driver",
                        Status::Warn,
                        format!(
                            "Version {raw}. Older than {LINUX_MIN_NVIDIA_MAJOR}.00: update the NVIDIA driver for current Vulkan, vkd3d-proton and DLSS stability."
                        ),
                    )
                };
                return Some(check);
            }
            found = Some(Check::new(
                "driver",
                "NVIDIA driver",
                Status::Info,
                "Proprietary NVIDIA kernel driver is active.",
            ));
        }
    }
    found
}

const LINUX_REMAPPERS: &[(&str, &str)] = &[
    ("antimicrox", "AntiMicroX"),
    ("input-remapper-service", "Input Remapper"),
    ("input-remapper-gtk", "Input Remapper"),
    ("xboxdrv", "xboxdrv"),
    ("sc-controller", "SC Controller"),
];

fn running_processes_in(proc_root: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(proc_root) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        let pid_name = entry.file_name();
        if !pid_name
            .to_str()
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        {
            continue;
        }
        if let Ok(comm) = fs::read_to_string(entry.path().join("comm")) {
            let name = comm.trim().to_ascii_lowercase();
            if !name.is_empty() {
                names.push(name);
            }
        }
        // Linux comm is truncated to 15 bytes (e.g. "input-remapper-" fits only 15 chars),
        // so also capture the executable basename (and script arg1 behind interpreters).
        if let Ok(cmdline) = fs::read(entry.path().join("cmdline")) {
            let mut parts = cmdline.split(|&b| b == 0).filter(|s| !s.is_empty());
            if let Some(arg0) = parts.next() {
                let text = String::from_utf8_lossy(arg0);
                if let Some(base) = text.rsplit('/').next().filter(|s| !s.is_empty()) {
                    let base = base.to_ascii_lowercase();
                    let is_interpreter = base.starts_with("python")
                        || matches!(base.as_str(), "env" | "sh" | "bash");
                    names.push(base);
                    if is_interpreter
                        && let Some(arg1) = parts.next().filter(|a| !a.starts_with(b"-"))
                    {
                        let script = String::from_utf8_lossy(arg1);
                        if let Some(sbase) = script.rsplit('/').next().filter(|s| !s.is_empty()) {
                            names.push(sbase.to_ascii_lowercase());
                        }
                    }
                }
            }
        }
    }
    names
}

fn check_controllers_in(proc_root: &Path) -> Check {
    let procs = running_processes_in(proc_root);
    let mut found: Vec<&'static str> = LINUX_REMAPPERS
        .iter()
        .filter(|(bin, _)| procs.iter().any(|p| p == bin))
        .map(|(_, label)| *label)
        .collect();
    found.dedup();
    let title = "Controller remappers";
    if found.is_empty() {
        Check::new(
            "remappers",
            title,
            Status::Ok,
            "None running. If buttons still feel swapped, turn off Steam Input for VODKA (when added to Steam) and any controller remappers.",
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

fn check_overlays_with(vkbasalt: Option<&OsStr>, obs_vkcapture: Option<&OsStr>) -> Option<Check> {
    let mut found = Vec::new();
    if vkbasalt.is_some_and(|v| v == OsStr::new("1")) {
        found.push("vkBasalt (ENABLE_VKBASALT=1)");
    }
    if obs_vkcapture.is_some_and(|v| v == OsStr::new("1")) {
        found.push("OBS Vulkan capture (OBS_VKCAPTURE=1)");
    }
    (!found.is_empty()).then(|| {
        Check::new(
            "overlays",
            "Overlays",
            Status::Warn,
            format!(
                "{} active: Vulkan capture or post-processing layers can crash Frame Generation or cost frames. Turn them off if you have problems.",
                found.join(", ")
            ),
        )
    })
}

fn memory(cache: &Path) -> Check {
    let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let gb = |name: &str| {
        text.lines()
            .find_map(|l| {
                l.strip_prefix(name)?
                    .split_whitespace()
                    .next()?
                    .parse::<f64>()
                    .ok()
            })
            .map(|n| n / 1048576.0)
    };
    let ram = gb("MemTotal:");
    let swap = gb("SwapTotal:");
    let free = cache
        .ancestors()
        .find(|p| p.is_absolute() && p.is_dir())
        .and_then(|p| rustix::fs::statvfs(p).ok())
        .map(|s| s.f_bavail as f64 * s.f_frsize as f64 / 1073741824.0);
    let fmt = |n: Option<f64>| {
        n.map(|v| format!("{v:.1} GiB"))
            .unwrap_or_else(|| "unknown".into())
    };
    let status = if ram.is_some_and(|n| n < 15.) || free.is_some_and(|n| n < 20.) {
        Status::Warn
    } else {
        Status::Info
    };
    Check::new(
        "memory",
        "Memory and disk",
        status,
        format!(
            "RAM {}, swap {}, free cache space {}",
            fmt(ram),
            fmt(swap),
            fmt(free)
        ),
    )
}

pub(crate) fn run_checks(config: &Config, root: &Path, console: &str, texture: &str) -> Vec<Check> {
    let env = super::Environment::capture();
    let (hw, count) = super::hardware::cached();
    let detail = format!(
        "{} adapter(s): {}. Guest selection unverified.",
        count,
        hw.gpu.as_deref().unwrap_or("unknown")
    );
    let mut checks = vec![Check::new("gpu", "Graphics card", Status::Info, detail)];
    checks.extend(check_driver_in(Path::new("/")));
    if let Some(bytes) = hw.vram_bytes {
        checks.extend(check_preset(
            &Facts {
                vram_gb: bytes as f64 / 1073741824.0,
            },
            console,
            texture,
        ));
    }
    checks.push(memory(&config.paths.cache_dir));
    checks.push(match env.selected_game(config) {
        Ok(exe) => crate::pcsetup::check_game_executable(&exe),
        Err(_) => check_game_files(&config.paths.game_dir),
    });
    match super::Install::resolve(&env, &config.paths.shader_replace) {
        Ok(i) if i.core.parent() == Some(root) && i.validate(&config.paths.larp_exe).is_ok() => {
            if let Some(reason) = crate::cpu::incompatibility(&i.core) {
                checks.push(cpu_check(reason));
            }
            let mut resolved = config.clone();
            if !config.paths.shader_replace.as_os_str().is_empty()
                || i.shaders != root.join("shader-replace")
            {
                resolved.paths.shader_replace = i.shaders;
            }
            checks.push(check_shader_replace(&resolved, root));
        }
        _ => checks.push(Check::new(
            "shaders",
            "Shader replacements",
            Status::Bad,
            "Check the selected installation.",
        )),
    }
    checks.push(check_controllers_in(Path::new("/proc")));
    checks.extend(check_overlays_with(
        env.value("ENABLE_VKBASALT"),
        env.value("OBS_VKCAPTURE"),
    ));
    checks.push(match super::dry_check(config.clone()) {
        Ok(_) => Check::new(
            "setup",
            "Linux setup",
            Status::Ok,
            "Files and runner found. Vulkan and gameplay are unverified.",
        ),
        Err(e) => Check::new("setup", "Linux setup", Status::Bad, format!("{e:#}")),
    });
    checks
}
pub(crate) fn apply(id: &str, config: &Config, root: &Path) -> Result<String> {
    ensure!(id == "shaders", "Unsupported system fix: {id}");
    let i = super::Install::resolve(&super::Environment::capture(), &config.paths.shader_replace)?;
    i.validate(&config.paths.larp_exe)?;
    ensure!(i.core.parent() == Some(root), "Invalid runtime folder");
    let mut resolved = config.clone();
    resolved.paths.shader_replace = i.shaders;
    let _installation = crate::instance::lock_setup(id, root, &resolved)?;
    shaders::clean_shaders(&resolved, root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn driver_check_reports_proprietary_legacy_nouveau_and_skips_non_nvidia() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();

        // Non-NVIDIA GPU produces no NVIDIA driver check.
        let amd_dev = root.join("sys/class/drm/card0/device");
        fs::create_dir_all(&amd_dev).unwrap();
        fs::write(amd_dev.join("uevent"), "DRIVER=amdgpu\nPCI_ID=1002:744C\n").unwrap();
        assert!(check_driver_in(root).is_none());

        // Nouveau triggers a warning on an NVIDIA PCI ID.
        let nv_dev = root.join("sys/class/drm/card1/device");
        fs::create_dir_all(nv_dev.join("driver/module")).unwrap();
        fs::write(nv_dev.join("uevent"), "DRIVER=nouveau\nPCI_ID=10DE:1E87\n").unwrap();
        let nouveau = check_driver_in(root).unwrap();
        assert_eq!(nouveau.status, Status::Warn);
        assert!(nouveau.detail.contains("nouveau"));

        // Connector entries without card<N> are ignored; proprietary R570+ is Ok.
        fs::write(nv_dev.join("uevent"), "DRIVER=nvidia\nPCI_ID=10DE:1E87\n").unwrap();
        fs::write(nv_dev.join("driver/module/version"), "620.85.02\n").unwrap();
        let ok = check_driver_in(root).unwrap();
        assert_eq!(ok.id, "driver");
        assert_eq!(ok.status, Status::Ok);
        assert_eq!(ok.detail, "Version 620.85.02.");

        // Older proprietary branches (< 570.00) warn with an update hint.
        fs::write(nv_dev.join("driver/module/version"), "550.144.03\n").unwrap();
        let old = check_driver_in(root).unwrap();
        assert_eq!(old.status, Status::Warn);
        assert!(old.detail.contains("Version 550.144.03."));
        assert!(old.detail.contains("570.00"));
    }

    #[test]
    fn controllers_and_overlays_detect_active_tools_and_stay_quiet_when_clean() {
        let dir = tempfile::tempdir().unwrap();
        let proc = dir.path();

        let clean = check_controllers_in(proc);
        assert_eq!(clean.status, Status::Ok);
        assert_eq!(clean.id, "remappers");

        // Truncated 15-byte comm + python script arg1 in cmdline detects input-remapper-service.
        let pid = proc.join("1234");
        fs::create_dir_all(&pid).unwrap();
        fs::write(pid.join("comm"), "input-remapper-\n").unwrap();
        fs::write(
            pid.join("cmdline"),
            b"/usr/bin/python3\0/usr/bin/input-remapper-service\0",
        )
        .unwrap();
        let non_pid = proc.join("self");
        fs::create_dir_all(&non_pid).unwrap();
        fs::write(non_pid.join("comm"), "antimicrox\n").unwrap();

        let active = check_controllers_in(proc);
        assert_eq!(active.status, Status::Warn);
        assert!(active.detail.contains("Input Remapper"));
        assert!(!active.detail.contains("AntiMicroX"));

        assert!(check_overlays_with(None, None).is_none());
        assert!(check_overlays_with(Some(OsStr::new("0")), Some(OsStr::new("0"))).is_none());
        let overlay = check_overlays_with(Some(OsStr::new("1")), None).unwrap();
        assert_eq!(overlay.status, Status::Warn);
        assert!(overlay.detail.contains("vkBasalt"));
    }
}
