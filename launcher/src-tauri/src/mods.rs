//! Mod Manager: lists the `.dll`/`.asi` mods the core loads (`apps/larp/src/mods.rs`)
//! and turns them on and off. A disabled mod is renamed to `<file>.disabled`, which
//! the core and plugin hosts such as ViceHook skip, so the core needs no list.
//!
//! Folders, in the core's search order: [`extra_dir`] (passed as `LARP_MODS_DIR`)
//! when set, then `mods` beside `vodka.exe`.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use serde::Serialize;

use crate::config::{Config, absolute};

const DISABLED: &str = "disabled";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModEntry {
    /// File name as loaded (`foo.asi`), without the `.disabled` suffix.
    pub name: String,
    /// Current path on disk (with `.disabled` when off).
    pub path: PathBuf,
    pub folder: PathBuf,
    pub kind: String,
    pub enabled: bool,
    pub size: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModFolder {
    pub path: PathBuf,
    pub exists: bool,
    /// `true` for the `mods` folder beside vodka.exe.
    pub default: bool,
}

#[derive(Debug, Serialize)]
pub struct ModList {
    pub folders: Vec<ModFolder>,
    pub mods: Vec<ModEntry>,
    /// VISE (github.com/letilav0/VISE) when installed beside vodka.exe.
    pub vise: Option<Vise>,
}

/// VISE install beside vodka.exe, toggled per its launcher contract
/// (`docs/launcher-integration.md`): the whole loader by `xinput1_4.dll` <->
/// `xinput1_4.dll.off`, each plugin/script by moving it to `.disabled/`.
#[derive(Debug, Serialize)]
pub struct Vise {
    pub dir: PathBuf,
    pub enabled: bool,
    pub plugins: Vec<ViseItem>,
    pub scripts: Vec<ViseItem>,
}

#[derive(Debug, Serialize)]
pub struct ViseItem {
    pub name: String,
    pub enabled: bool,
    pub size: u64,
}

/// The `mods` folder beside the configured vodka.exe.
pub fn default_dir(config: &Config) -> Option<PathBuf> {
    let exe = &config.paths.larp_exe;
    if exe.as_os_str().is_empty() {
        return None;
    }
    absolute(exe).ok()?.parent().map(|d| d.join("mods"))
}

/// The extra mods folder: `paths.modsDir`, else the user's own `LARP_MODS_DIR`, so a
/// variable set before the launcher had this setting keeps working.
pub fn extra_dir(config: &Config) -> Option<PathBuf> {
    let dir = if config.paths.mods_dir.as_os_str().is_empty() {
        PathBuf::from(std::env::var_os("LARP_MODS_DIR")?)
    } else {
        config.paths.mods_dir.clone()
    };
    if dir.as_os_str().is_empty() {
        return None;
    }
    absolute(&dir).ok()
}

/// Mod folders in the core's search order, duplicates removed.
pub fn folders(config: &Config) -> Vec<(PathBuf, bool)> {
    let mut out: Vec<(PathBuf, bool)> = Vec::new();
    if let Some(dir) = extra_dir(config) {
        out.push((dir, false));
    }
    if let Some(dir) = default_dir(config)
        && !out.iter().any(|(d, _)| same(d, &dir))
    {
        out.push((dir, true));
    }
    out
}

fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .eq_ignore_ascii_case(&b.to_string_lossy())
}

fn ext_is(name: &str, ext: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// For a file name, `(loaded name, kind, enabled)` when it is a mod, on or off.
fn classify(file_name: &str) -> Option<(String, String, bool)> {
    let (name, enabled) = if ext_is(file_name, DISABLED) {
        (
            file_name[..file_name.len() - DISABLED.len() - 1].to_string(),
            false,
        )
    } else {
        (file_name.to_string(), true)
    };
    let kind = ["dll", "asi"].into_iter().find(|k| ext_is(&name, k))?;
    Some((name, kind.to_string(), enabled))
}

pub fn list(config: &Config) -> ModList {
    let mut folder_list = Vec::new();
    let mut mods = Vec::new();
    for (dir, default) in folders(config) {
        let entries = fs::read_dir(&dir).ok();
        folder_list.push(ModFolder {
            path: dir.clone(),
            exists: entries.is_some(),
            default,
        });
        let mut here: Vec<ModEntry> = entries
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(|e| {
                let file_name = e.file_name().to_string_lossy().into_owned();
                let (name, kind, enabled) = classify(&file_name)?;
                Some(ModEntry {
                    name,
                    path: e.path(),
                    folder: dir.clone(),
                    kind,
                    enabled,
                    size: e.metadata().map(|m| m.len()).unwrap_or(0),
                })
            })
            .collect();
        here.sort_by_key(|m| m.name.to_ascii_lowercase());
        mods.extend(here);
    }
    ModList {
        folders: folder_list,
        mods,
        vise: vise(config),
    }
}

const VISE_PROXY: &str = "xinput1_4.dll";
const VISE_PROXY_OFF: &str = "xinput1_4.dll.off";

/// `(folder, extension)` for a VISE item kind.
fn vise_kind(kind: &str) -> Result<(&'static str, &'static str)> {
    match kind {
        "plugin" => Ok(("plugins", "asi")),
        "script" => Ok(("scripts", "luau")),
        _ => anyhow::bail!("Unknown VISE item kind"),
    }
}

/// The folder beside vodka.exe, when VISE (`vise_core.dll`) is installed there.
fn vise_dir(config: &Config) -> Option<PathBuf> {
    let dir = default_dir(config)?.parent()?.to_path_buf();
    dir.join("vise_core.dll").is_file().then_some(dir)
}

fn vise_items(dir: &Path, folder: &str, ext: &str) -> Vec<ViseItem> {
    let mut items: Vec<ViseItem> = [
        (dir.join(folder), true),
        (dir.join(folder).join(".disabled"), false),
    ]
    .into_iter()
    .flat_map(|(path, enabled)| {
        fs::read_dir(path)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(move |e| {
                let name = e.file_name().to_string_lossy().into_owned();
                ext_is(&name, ext).then(|| ViseItem {
                    name,
                    enabled,
                    size: e.metadata().map(|m| m.len()).unwrap_or(0),
                })
            })
    })
    .collect();
    items.sort_by_key(|i| i.name.to_ascii_lowercase());
    items
}

fn vise(config: &Config) -> Option<Vise> {
    let dir = vise_dir(config)?;
    Some(Vise {
        enabled: dir.join(VISE_PROXY).is_file(),
        plugins: vise_items(&dir, "plugins", "asi"),
        scripts: vise_items(&dir, "scripts", "luau"),
        dir,
    })
}

/// Turns VISE as a whole on or off (`xinput1_4.dll` <-> `xinput1_4.dll.off`),
/// never overwriting another `xinput1_4.dll`.
pub fn set_vise_enabled(config: &Config, enabled: bool) -> Result<()> {
    let dir = vise_dir(config).context("VISE is not installed beside vodka.exe")?;
    let (on, off) = (dir.join(VISE_PROXY), dir.join(VISE_PROXY_OFF));
    let (from, to) = if enabled { (off, on) } else { (on, off) };
    if !from.is_file() {
        return Ok(());
    }
    ensure!(
        !to.exists(),
        "{} already exists; move it away first so VISE does not overwrite it",
        to.display()
    );
    fs::rename(&from, &to).context("Renaming xinput1_4.dll (close the game if it is running)")?;
    Ok(())
}

/// Moves one VISE plugin (`.asi`) or script (`.luau`) between its folder and
/// that folder's `.disabled/`, as `tools/vise-manage.py` does.
pub fn set_vise_item_enabled(config: &Config, kind: &str, name: &str, enabled: bool) -> Result<()> {
    let dir = vise_dir(config).context("VISE is not installed beside vodka.exe")?;
    let (folder, ext) = vise_kind(kind)?;
    ensure!(
        !name.contains(['/', '\\']) && !name.contains("..") && ext_is(name, ext),
        "Invalid VISE {kind} name"
    );
    let active = dir.join(folder);
    let disabled = active.join(".disabled");
    let (from, to) = if enabled {
        (disabled.join(name), active.join(name))
    } else {
        (active.join(name), disabled.join(name))
    };
    ensure!(from.is_file(), "{} no longer exists", from.display());
    ensure!(
        !to.exists(),
        "{} already exists; remove one of the two copies first",
        to.display()
    );
    fs::create_dir_all(to.parent().context("Invalid VISE path")?).context("Creating .disabled")?;
    fs::rename(&from, &to)
        .with_context(|| format!("Moving {name} (close the game if it is running)"))?;
    Ok(())
}

/// Turns the mod at `path` on or off by renaming it. `path` must be a mod file
/// directly inside one of the configured mod folders.
pub fn set_enabled(config: &Config, path: &Path, enabled: bool) -> Result<PathBuf> {
    let path = absolute(path)?;
    let parent = path.parent().context("Invalid mod path")?;
    ensure!(
        folders(config).iter().any(|(d, _)| same(d, parent)),
        "That file is not in a mod folder"
    );
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .context("Invalid mod path")?;
    let (name, _, is_enabled) = classify(&file_name).context("Not a .dll or .asi mod")?;
    ensure!(
        path.is_file(),
        "The mod file no longer exists: {}",
        path.display()
    );
    if is_enabled == enabled {
        return Ok(path);
    }
    let target = if enabled {
        parent.join(&name)
    } else {
        parent.join(format!("{name}.{DISABLED}"))
    };
    ensure!(
        !target.exists(),
        "{} already exists; remove one of the two copies first",
        target.display()
    );
    fs::rename(&path, &target)
        .with_context(|| format!("Renaming {name} (close the game if it is running)"))?;
    Ok(target)
}

/// The folder to open in Explorer: the custom folder when set, else `mods` beside
/// vodka.exe, created when missing.
pub fn open_target(config: &Config) -> Result<PathBuf> {
    let (dir, _) = folders(config)
        .into_iter()
        .next()
        .context("Set VODKA Core (vodka.exe) or a mods folder first")?;
    fs::create_dir_all(&dir).context("Creating the mods folder")?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::classify;

    #[test]
    fn classifies_mods_on_and_off() {
        assert_eq!(
            classify("a.asi"),
            Some(("a.asi".into(), "asi".into(), true))
        );
        assert_eq!(
            classify("B.DLL.disabled"),
            Some(("B.DLL".into(), "dll".into(), false))
        );
        assert_eq!(classify("readme.txt"), None);
        assert_eq!(classify("x.ini.disabled"), None);
    }
}
