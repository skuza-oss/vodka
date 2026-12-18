//! Save profiles: separate sets of game saves the player switches between
//! on the Play screen. The default profile is the title's own `saves`
//! folder (`<data>\7952987A\saves`), so existing saves stay where they
//! are; a named profile keeps its saves in `profiles\<name>\saves` beside
//! it. The game is told which one to use with `LARP_SAVE_PROFILE` (see
//! `larp_hle::runtime::Title::saves`). Each profile also has its own
//! persistent local storage, where the game keeps its own options menu
//! ([`storage_dir`]). The graphics settings (`crate::settings::path`) and
//! the caches (shaders, images) are shared by every profile; a profile can
//! link a settings profile (`crate::settings_profiles`) that the launcher
//! switches to when the profile is picked.
//!
//! Each profile also has a look (a built-in icon and color, or a picture of
//! the player's own), its own `mods` folder and a switch for whether the
//! shared mods (`mods` beside `vodka.exe`) load too, all kept in its folder
//! (`profile.json`, `picture.*`, `mods`). The default profile keeps them in
//! `default-profile` beside `saves`. Everything lives in the data folder, which
//! updates never write to (`updater::allowed_release_entry`).
//!
//! Nothing here deletes saves: deleting a profile moves its folder to
//! `profiles-deleted\<name>-<time>`, where the player can still get it back.

use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use anyhow::{Context, Result, bail, ensure};
use base64::prelude::{BASE64_STANDARD, Engine as _};
use serde::{Deserialize, Serialize};

use crate::save_import::{TITLE, story_slots};

pub use larp_profile::MAX_NAME;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// Empty for the default profile.
    pub name: String,
    /// Story save slots (`SARC*`).
    pub slots: usize,
    /// Newest save, seconds since 1970 (0 if none).
    pub newest: u64,
    /// Built-in icon and accent color ids (the launcher draws them).
    pub icon: String,
    pub color: String,
    /// The player's own picture as a `data:` URL, if one is set.
    pub picture: Option<String>,
    /// Whether the shared mods load as well as the profile's own.
    pub shared_mods: bool,
    /// `.dll` and `.asi` files in the profile's own `mods` folder.
    pub mods: usize,
    /// The linked settings profile, or empty for none.
    pub settings_profile: String,
}

/// A profile's look and mod choice, kept in its `profile.json`. Missing or
/// unreadable fields fall back to the defaults, so an older or damaged file
/// never stops the launcher.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Meta {
    pub version: u32,
    pub icon: String,
    pub color: String,
    pub shared_mods: bool,
    /// The settings profile picked with this one (its name in
    /// `launcher-config.json`), or empty to keep the current settings.
    pub settings_profile: String,
}

impl Default for Meta {
    fn default() -> Self {
        Self {
            version: 1,
            icon: String::new(),
            color: String::new(),
            shared_mods: true,
            settings_profile: String::new(),
        }
    }
}

/// Largest picture accepted, in bytes.
pub const MAX_PICTURE: u64 = 4 * 1024 * 1024;
pub(crate) const PICTURE_STEM: &str = "picture";

fn title_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(TITLE)
}

pub(crate) fn profiles_dir(data_dir: &Path) -> PathBuf {
    title_dir(data_dir).join(larp_profile::PROFILES)
}

/// The folder that holds profile `name`'s `saves` and its save backups: the
/// title folder for the default profile, `profiles\<name>` for a named one.
pub fn root_dir(data_dir: &Path, name: &str) -> PathBuf {
    if name.is_empty() {
        title_dir(data_dir)
    } else {
        profiles_dir(data_dir).join(name)
    }
}

/// The folder with profile `name`'s look, picture and mods (empty: the
/// default profile, whose folder is `default-profile`).
pub fn meta_dir(data_dir: &Path, name: &str) -> PathBuf {
    if name.is_empty() {
        title_dir(data_dir).join("default-profile")
    } else {
        profiles_dir(data_dir).join(name)
    }
}

/// Profile `name`'s own mods folder.
pub fn mods_dir(data_dir: &Path, name: &str) -> PathBuf {
    meta_dir(data_dir, name).join("mods")
}

/// Profile `name`'s persistent local storage, where the game keeps its own
/// options menu (`settings\settings.xml`): `7952987A\storage` for the
/// default profile, `profiles\<name>\storage` for a named one (see
/// `larp_hle::runtime::Title::profile_storage`).
pub fn storage_dir(data_dir: &Path, name: &str) -> PathBuf {
    larp_profile::path(&title_dir(data_dir), name, larp_profile::STORAGE)
}

/// Gives profile `to`, which has no storage yet, a copy of profile `from`'s,
/// so it starts with the same in-game options. A named profile without its
/// own storage yet is still using the default profile's (the game copies it
/// in on its first run), so that is copied instead.
pub fn copy_storage(data_dir: &Path, from: &str, to: &str) -> Result<()> {
    ensure!(
        exists(data_dir, from) && exists(data_dir, to),
        "That profile no longer exists"
    );
    let target = storage_dir(data_dir, to);
    if target.exists() {
        return Ok(());
    }
    let own = storage_dir(data_dir, from);
    let source = if own.is_dir() {
        own
    } else {
        storage_dir(data_dir, "")
    };
    if source.is_dir() {
        ensure_unlinked(data_dir, &target)?;
        copy_tree(&source, &target).context("Copying the in-game options")?;
    }
    Ok(())
}

/// The saves folder of profile `name` (empty: the default profile).
pub fn saves_dir(data_dir: &Path, name: &str) -> PathBuf {
    larp_profile::path(&title_dir(data_dir), name, larp_profile::SAVES)
}

/// Where named profile `name` kept a `settings.ini` of its own before every
/// profile shared one (`crate::settings_profiles::adopt_save_profile_settings`).
pub fn legacy_settings_file(data_dir: &Path, name: &str) -> PathBuf {
    profiles_dir(data_dir).join(name).join(larp_profile::SETTINGS)
}

/// `name` trimmed, if it can name a profile folder: the rule the game
/// checks again ([`larp_profile::name_problem`]).
pub fn check_name(name: &str) -> Result<String> {
    let name = name.trim();
    if let Some(problem) = larp_profile::name_problem(name) {
        bail!(problem);
    }
    Ok(name.to_owned())
}

/// The named profiles' folder names, sorted case-insensitively.
fn names(data_dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(profiles_dir(data_dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| check_name(name).is_ok_and(|checked| checked == *name))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

/// The existing profile called `name`, ignoring case (Windows folders do).
fn find(data_dir: &Path, name: &str) -> Option<String> {
    names(data_dir)
        .into_iter()
        .find(|existing| existing.to_lowercase() == name.to_lowercase())
}

/// Whether profile `name` exists (the default one always does).
pub fn exists(data_dir: &Path, name: &str) -> bool {
    name.is_empty() || find(data_dir, name).is_some_and(|found| found == name)
}

/// The default profile, then every named one.
pub fn list(data_dir: &Path) -> Vec<Profile> {
    std::iter::once(String::new())
        .chain(names(data_dir))
        .map(|name| {
            let (slots, newest) = story_slots(&saves_dir(data_dir, &name));
            let meta = read_meta(data_dir, &name);
            Profile {
                picture: picture_url(data_dir, &name),
                mods: count_mods(&mods_dir(data_dir, &name)),
                slots,
                newest,
                icon: meta.icon,
                color: meta.color,
                shared_mods: meta.shared_mods,
                settings_profile: meta.settings_profile,
                name,
            }
        })
        .collect()
}

fn ensure_free(data_dir: &Path, name: &str) -> Result<()> {
    if let Some(existing) = find(data_dir, name) {
        bail!("There is already a profile called {existing}");
    }
    Ok(())
}

/// Whether `meta` is of a link: a symbolic link, or on Windows any reparse
/// point (a junction too), as `save_import` checks.
pub(crate) fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.is_symlink()
}

/// Refuses `path`, inside the title's data folder, when it or a folder
/// between that folder and it is a link: profile changes write only inside
/// the data folder, never through a link someone left there. Parts that do
/// not exist yet are fine; the launcher makes them as plain folders.
pub(crate) fn ensure_unlinked(data_dir: &Path, path: &Path) -> Result<()> {
    let base = title_dir(data_dir);
    let inside = path
        .strip_prefix(&base)
        .with_context(|| format!("{} is outside the data folder", path.display()))?;
    let mut current = base;
    for part in inside.components() {
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(meta) if linked(&meta) => bail!(
                "{} is a link. Profiles only write inside the data folder: remove the link and try again.",
                current.display()
            ),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Err(error) => {
                return Err(error).with_context(|| format!("Checking {}", current.display()));
            }
        }
    }
    Ok(())
}

/// Copies folder `from` to `to`, which callers check with [`ensure_unlinked`].
/// A link or special file in `from` is refused rather than followed, and
/// every file is made new, so the copy never writes through an existing one.
pub(crate) fn copy_tree(from: &Path, to: &Path) -> Result<u64> {
    fs::create_dir_all(to)?;
    let mut copied = 0;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        let meta = fs::symlink_metadata(entry.path())?;
        if linked(&meta) || !(meta.is_dir() || meta.is_file()) {
            bail!(
                "{} is a link or special file. Profiles copy only plain files and folders.",
                entry.path().display()
            );
        }
        if meta.is_dir() {
            copied += copy_tree(&entry.path(), &target)?;
        } else {
            let mut input = fs::File::open(entry.path())
                .with_context(|| format!("Opening {}", entry.path().display()))?;
            let mut output = fs::File::create_new(&target)
                .with_context(|| format!("Creating {}", target.display()))?;
            std::io::copy(&mut input, &mut output)
                .with_context(|| format!("Copying {}", entry.path().display()))?;
            copied += 1;
        }
    }
    Ok(copied)
}

/// Makes profile `name`: empty, or as a copy of `copy_from` (empty for the
/// default profile): its saves, look, picture and mods. Returns the checked
/// name.
pub fn create(data_dir: &Path, name: &str, copy_from: Option<&str>) -> Result<String> {
    let name = check_name(name)?;
    ensure_free(data_dir, &name)?;
    let to = saves_dir(data_dir, &name);
    ensure_unlinked(data_dir, &to)?;
    let made = (|| -> Result<()> {
        match copy_from {
            Some(source) => {
                ensure!(
                    exists(data_dir, source),
                    "The profile to copy no longer exists"
                );
                let from = saves_dir(data_dir, source);
                if from.is_dir() {
                    copy_tree(&from, &to).context("Copying the saves")?;
                } else {
                    fs::create_dir_all(&to)?;
                }
                let from_meta = meta_dir(data_dir, source);
                let to_meta = meta_dir(data_dir, &name);
                let mods = from_meta.join("mods");
                ensure_unlinked(data_dir, &to_meta.join("mods"))?;
                if mods.is_dir() {
                    copy_tree(&mods, &to_meta.join("mods")).context("Copying the mods")?;
                }
                for entry in fs::read_dir(&from_meta).into_iter().flatten().flatten() {
                    let file = entry.file_name();
                    let is_meta = file == "profile.json"
                        || Path::new(&file)
                            .file_stem()
                            .is_some_and(|stem| stem == PICTURE_STEM);
                    if is_meta && entry.file_type().is_ok_and(|t| t.is_file()) {
                        fs::copy(entry.path(), to_meta.join(&file))
                            .context("Copying the profile's look")?;
                    }
                }
            }
            None => fs::create_dir_all(&to).with_context(|| format!("Creating {}", to.display()))?,
        }
        Ok(())
    })();
    if let Err(error) = made {
        // Leave no half-made profile behind (its folder was checked above).
        let _ = fs::remove_dir_all(meta_dir(data_dir, &name));
        return Err(error);
    }
    Ok(name)
}

/// Renames named profile `from` to `to`; returns the checked new name.
pub fn rename(data_dir: &Path, from: &str, to: &str) -> Result<String> {
    ensure!(!from.is_empty(), "The default profile cannot be renamed");
    ensure!(exists(data_dir, from), "That profile no longer exists");
    let to = check_name(to)?;
    if to == from {
        return Ok(to);
    }
    // A change of case alone is the same folder on Windows: allowed.
    if to.to_lowercase() != from.to_lowercase() {
        ensure_free(data_dir, &to)?;
    }
    let base = profiles_dir(data_dir);
    fs::rename(base.join(from), base.join(&to))
        .with_context(|| format!("Renaming profile {from} (is the game still running?)"))?;
    Ok(to)
}

/// Moves named profile `name` to `profiles-deleted`; returns where it went.
pub fn delete(data_dir: &Path, name: &str) -> Result<PathBuf> {
    ensure!(!name.is_empty(), "The default profile cannot be deleted");
    ensure!(exists(data_dir, name), "That profile no longer exists");
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let bin = title_dir(data_dir).join("profiles-deleted");
    fs::create_dir_all(&bin)?;
    let target = bin.join(format!("{name}-{stamp}"));
    fs::rename(profiles_dir(data_dir).join(name), &target)
        .with_context(|| format!("Moving profile {name} away (is the game still running?)"))?;
    Ok(target)
}

/// A free profile name starting with `base`: `base`, `base 2`, `base 3`...
pub fn free_name(data_dir: &Path, base: &str) -> String {
    let base: String = base.chars().take(MAX_NAME - 4).collect();
    // Cutting can leave a trailing dot, which a name cannot end with.
    let base = base.trim().trim_end_matches(['.', ' ']);
    (1..)
        .map(|n| {
            if n == 1 {
                base.to_owned()
            } else {
                format!("{base} {n}")
            }
        })
        .find(|name| find(data_dir, name).is_none())
        .unwrap_or_default()
}

/// Profile `name`'s `profile.json`, or the defaults.
pub fn read_meta(data_dir: &Path, name: &str) -> Meta {
    fs::read(meta_dir(data_dir, name).join("profile.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub(crate) fn write_meta(data_dir: &Path, name: &str, meta: &Meta) -> Result<()> {
    ensure!(exists(data_dir, name), "That profile no longer exists");
    let dir = meta_dir(data_dir, name);
    ensure_unlinked(data_dir, &dir)?;
    fs::create_dir_all(&dir)?;
    let file = dir.join("profile.json");
    let staged = dir.join("profile.json.new");
    fs::write(&staged, serde_json::to_vec_pretty(meta)?)?;
    fs::rename(&staged, &file).with_context(|| format!("Saving {}", file.display()))?;
    Ok(())
}

/// A short lowercase id (`star`, `orange`), or empty for the default.
pub(crate) fn check_id(id: &str) -> Result<String> {
    let id = id.trim();
    ensure!(
        id.len() <= 16
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
        "Unknown profile icon or color"
    );
    Ok(id.to_owned())
}

/// Sets profile `name`'s built-in icon and color.
pub fn set_look(data_dir: &Path, name: &str, icon: &str, color: &str) -> Result<()> {
    let meta = Meta {
        icon: check_id(icon)?,
        color: check_id(color)?,
        ..read_meta(data_dir, name)
    };
    write_meta(data_dir, name, &meta)
}

/// Links profile `name` to settings profile `link` (empty: no link).
pub fn set_settings_profile(data_dir: &Path, name: &str, link: &str) -> Result<()> {
    let link = link.trim();
    ensure!(
        link.chars().count() <= MAX_NAME && !link.contains(char::is_control),
        "Unknown settings profile"
    );
    let meta = Meta {
        settings_profile: link.to_owned(),
        ..read_meta(data_dir, name)
    };
    write_meta(data_dir, name, &meta)
}

/// Points every profile linked to settings profile `from` at `to` instead
/// (empty: unlinks them), after it was renamed or deleted.
pub fn relink_settings_profile(data_dir: &Path, from: &str, to: &str) -> Result<()> {
    for name in std::iter::once(String::new()).chain(names(data_dir)) {
        if read_meta(data_dir, &name).settings_profile == from {
            set_settings_profile(data_dir, &name, to)?;
        }
    }
    Ok(())
}

/// Sets whether the shared mods load for profile `name` as well as its own.
pub fn set_shared_mods(data_dir: &Path, name: &str, shared: bool) -> Result<()> {
    let meta = Meta {
        shared_mods: shared,
        ..read_meta(data_dir, name)
    };
    write_meta(data_dir, name, &meta)
}

/// The image type of `bytes` from its first bytes: its file extension and
/// MIME type, if it is a PNG, JPEG, WebP or GIF.
pub(crate) fn image_kind(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("png", "image/png"))
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("jpg", "image/jpeg"))
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(("gif", "image/gif"))
    } else {
        None
    }
}

pub(crate) fn picture_files(data_dir: &Path, name: &str) -> Vec<PathBuf> {
    fs::read_dir(meta_dir(data_dir, name))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.file_stem().is_some_and(|stem| stem == PICTURE_STEM))
        .collect()
}

/// Copies the image at `source` in as profile `name`'s picture, or with no
/// `source` goes back to the built-in icon. The original file is not touched.
pub fn set_picture(data_dir: &Path, name: &str, source: Option<&Path>) -> Result<()> {
    ensure!(exists(data_dir, name), "That profile no longer exists");
    let new = match source {
        Some(source) => {
            let size = fs::metadata(source)
                .with_context(|| format!("Reading {}", source.display()))?
                .len();
            ensure!(
                size <= MAX_PICTURE,
                "Pick a picture under {} MB",
                MAX_PICTURE >> 20
            );
            let bytes =
                fs::read(source).with_context(|| format!("Reading {}", source.display()))?;
            let (ext, _) = image_kind(&bytes).context("Pick a PNG, JPEG, WebP or GIF picture")?;
            Some((ext, bytes))
        }
        None => None,
    };
    let dir = meta_dir(data_dir, name);
    ensure_unlinked(data_dir, &dir)?;
    fs::create_dir_all(&dir)?;
    for old in picture_files(data_dir, name) {
        fs::remove_file(&old).with_context(|| format!("Removing {}", old.display()))?;
    }
    if let Some((ext, bytes)) = new {
        fs::write(dir.join(format!("{PICTURE_STEM}.{ext}")), bytes)
            .context("Saving the picture")?;
    }
    Ok(())
}

/// Profile `name`'s picture as a `data:` URL, if it has a usable one.
fn picture_url(data_dir: &Path, name: &str) -> Option<String> {
    picture_files(data_dir, name).into_iter().find_map(|path| {
        if fs::metadata(&path).ok()?.len() > MAX_PICTURE {
            return None;
        }
        let bytes = fs::read(&path).ok()?;
        let (_, mime) = image_kind(&bytes)?;
        Some(format!(
            "data:{mime};base64,{}",
            BASE64_STANDARD.encode(&bytes)
        ))
    })
}

/// The `.dll` and `.asi` mods directly in `dir`, the files the game loads.
pub fn count_mods(dir: &Path) -> usize {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_file()))
        .filter(|entry| {
            Path::new(&entry.file_name())
                .extension()
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("dll") || ext.eq_ignore_ascii_case("asi")
                })
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_MAGIC: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

    /// One complete story save named `name`, in the game's versioned layout
    /// (as `save_import`'s tests write it), so `story_slots` counts it.
    fn slot(saves: &Path, name: &str) {
        use crate::save_import::save_layout;
        let dir = save_layout::container_dir(&saves.join("user").join("container"), name).join("v1");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("manifest"), save_layout::manifest(name, "", &["story"])).unwrap();
        fs::write(dir.join("blobs"), 1u32.to_le_bytes()).unwrap();
        fs::write(dir.join("0"), b"story").unwrap();
    }

    /// A junction at `link` to `target`: a link Windows makes without admin rights.
    #[cfg(windows)]
    fn junction(link: &Path, target: &Path) {
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
    }

    /// Nothing is written through a link in the data folder, and a link in a
    /// profile being copied is refused rather than followed.
    #[cfg(windows)]
    #[test]
    fn profile_changes_never_write_or_copy_through_links() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let outside = dir.path().join("outside");
        fs::create_dir_all(title_dir(&data)).unwrap();
        fs::create_dir_all(&outside).unwrap();

        // `profiles` itself pointing elsewhere.
        junction(&profiles_dir(&data), &outside);
        let error = create(&data, "Main", None).unwrap_err();
        assert!(error.to_string().contains("is a link"), "{error}");
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
        fs::remove_dir(profiles_dir(&data)).unwrap();

        // A link inside the profile to copy.
        slot(&saves_dir(&data, ""), "SARC0");
        let secret = dir.path().join("secret");
        fs::create_dir_all(&secret).unwrap();
        fs::write(secret.join("key"), b"private").unwrap();
        junction(&saves_dir(&data, "").join("linked"), &secret);
        let error = create(&data, "Copy", Some("")).unwrap_err();
        assert!(format!("{error:#}").contains("is a link or special file"), "{error:#}");
        assert!(!profiles_dir(&data).join("Copy").join("saves").join("linked").exists());

        // The import's targets are checked the same way.
        create(&data, "Main", None).unwrap();
        let mods = mods_dir(&data, "Main");
        junction(&mods, &outside);
        assert!(ensure_unlinked(&data, &mods.join("x.asi")).is_err());
        assert!(ensure_unlinked(&data, &saves_dir(&data, "Main").join("x")).is_ok());
        assert!(ensure_unlinked(&data, &outside).is_err(), "outside the data folder");
    }

    #[test]
    fn names_are_checked() {
        assert_eq!(check_name("  Main story ").unwrap(), "Main story");
        for bad in [
            "", "a/b", "..", "x.", "CON", "com3.txt", "default", "DEFAULT",
        ] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
        assert!(check_name(&"x".repeat(MAX_NAME + 1)).is_err());
        assert!(check_name("COM10").is_ok());
    }

    #[test]
    fn profiles_live_beside_the_default_saves() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        slot(&saves_dir(data, ""), "SARC0");
        assert_eq!(saves_dir(data, ""), data.join("7952987A").join("saves"));
        let listed = list(data);
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].name.as_str(), listed[0].slots), ("", 1));
        assert!(listed[0].shared_mods && listed[0].picture.is_none() && listed[0].mods == 0);

        assert_eq!(create(data, "Modded", None).unwrap(), "Modded");
        assert!(saves_dir(data, "Modded").is_dir());
        assert!(
            create(data, "modded", None).is_err(),
            "names differing in case collide"
        );

        create(data, "Backup", Some("")).unwrap();
        let backup = list(data).into_iter().find(|p| p.name == "Backup").unwrap();
        assert_eq!(backup.slots, 1);
        let names: Vec<_> = list(data).into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["", "Backup", "Modded"]);
    }

    #[test]
    fn rename_and_delete_keep_the_saves() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        create(data, "Run", None).unwrap();
        slot(&saves_dir(data, "Run"), "SARC1");
        create(data, "Other", None).unwrap();

        assert!(rename(data, "Run", "other").is_err());
        assert!(rename(data, "", "x").is_err());
        assert_eq!(rename(data, "Run", "100 run").unwrap(), "100 run");
        assert!(exists(data, "100 run") && !exists(data, "Run"));

        let moved = delete(data, "100 run").unwrap();
        assert!(!exists(data, "100 run"));
        let container = moved.join("saves").join("user").join("container");
        assert!(crate::save_import::save_layout::container_dir(&container, "SARC1").is_dir());
        assert!(delete(data, "").is_err());
        assert!(saves_dir(data, "").parent().unwrap().is_dir());
    }

    #[test]
    fn look_and_mods_live_in_the_profile_folder() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        assert_eq!(
            meta_dir(data, ""),
            data.join("7952987A").join("default-profile")
        );
        create(data, "Clean", None).unwrap();
        assert_eq!(
            mods_dir(data, "Clean"),
            data.join("7952987A")
                .join("profiles")
                .join("Clean")
                .join("mods")
        );

        set_look(data, "Clean", "star", "teal").unwrap();
        set_shared_mods(data, "Clean", false).unwrap();
        let meta = read_meta(data, "Clean");
        assert_eq!(
            (meta.icon.as_str(), meta.color.as_str(), meta.shared_mods),
            ("star", "teal", false)
        );
        assert!(set_look(data, "Clean", "../x", "").is_err());
        assert!(
            set_look(data, "Gone", "star", "").is_err(),
            "no profile folder is made for a missing name"
        );
        assert!(!meta_dir(data, "Gone").exists());

        // A damaged or older file falls back to the defaults.
        fs::write(meta_dir(data, "Clean").join("profile.json"), b"{not json").unwrap();
        assert_eq!(read_meta(data, "Clean"), Meta::default());
        fs::write(
            meta_dir(data, "Clean").join("profile.json"),
            br#"{"icon":"car","future":1}"#,
        )
        .unwrap();
        let meta = read_meta(data, "Clean");
        assert_eq!((meta.icon.as_str(), meta.shared_mods), ("car", true));

        let mods = mods_dir(data, "Clean");
        fs::create_dir_all(mods.join("sub")).unwrap();
        for file in ["a.dll", "b.ASI", "readme.txt", "sub/c.dll"] {
            fs::write(mods.join(file), b"x").unwrap();
        }
        assert_eq!(count_mods(&mods), 2);
        assert_eq!(list(data)[1].mods, 2);
    }

    #[test]
    fn pictures_are_checked_copied_and_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let png = dir.path().join("me.png");
        fs::write(&png, [PNG_MAGIC, b"rest"].concat()).unwrap();
        let text = dir.path().join("me.jpg");
        fs::write(&text, b"not a picture").unwrap();

        set_picture(data, "", Some(&png)).unwrap();
        assert!(meta_dir(data, "").join("picture.png").is_file());
        assert!(png.is_file(), "the original stays where it was");
        let url = list(data)[0].picture.clone().unwrap();
        assert!(url.starts_with("data:image/png;base64,iVBORw0KGg"), "{url}");

        assert!(set_picture(data, "", Some(&text)).is_err());
        assert!(
            meta_dir(data, "").join("picture.png").is_file(),
            "a bad pick keeps the old picture"
        );

        set_picture(data, "", None).unwrap();
        assert!(list(data)[0].picture.is_none());
    }

    #[test]
    fn duplicates_copy_saves_look_picture_and_mods() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        slot(&saves_dir(data, ""), "SARC0");
        let png = dir.path().join("me.png");
        fs::write(&png, PNG_MAGIC).unwrap();
        set_picture(data, "", Some(&png)).unwrap();
        set_look(data, "", "skull", "red").unwrap();
        fs::create_dir_all(mods_dir(data, "")).unwrap();
        fs::write(mods_dir(data, "").join("m.dll"), b"x").unwrap();

        create(data, "Copy", Some("")).unwrap();
        let copy = list(data).into_iter().find(|p| p.name == "Copy").unwrap();
        assert_eq!((copy.slots, copy.mods, copy.icon.as_str()), (1, 1, "skull"));
        assert!(copy.picture.is_some());

        let fresh = create(data, "Fresh", None).unwrap();
        let fresh = list(data).into_iter().find(|p| p.name == fresh).unwrap();
        assert_eq!(
            (fresh.slots, fresh.mods, fresh.picture.is_none()),
            (0, 0, true)
        );

        // Renaming and deleting take the look and mods along.
        rename(data, "Copy", "Moved").unwrap();
        assert!(mods_dir(data, "Moved").join("m.dll").is_file());
        let moved = delete(data, "Moved").unwrap();
        assert!(moved.join("mods").join("m.dll").is_file() && moved.join("picture.png").is_file());
    }

    #[test]
    fn new_profiles_get_a_copy_of_the_in_game_options() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let options = |name: &str| {
            storage_dir(data, name)
                .join("settings")
                .join("settings.xml")
        };
        fs::create_dir_all(options("").parent().unwrap()).unwrap();
        fs::write(options(""), "gamma 15").unwrap();
        assert_eq!(storage_dir(data, ""), data.join("7952987A").join("storage"));

        // An older profile without its own storage copies the default's.
        create(data, "Old", None).unwrap();
        create(data, "New", None).unwrap();
        copy_storage(data, "Old", "New").unwrap();
        assert_eq!(fs::read_to_string(options("New")).unwrap(), "gamma 15");
        assert!(
            !storage_dir(data, "Old").exists(),
            "the source is left alone"
        );

        // A profile's own storage is copied, and existing storage is kept.
        fs::write(options("New"), "gamma 40").unwrap();
        create(data, "Copy", Some("New")).unwrap();
        copy_storage(data, "New", "Copy").unwrap();
        assert_eq!(fs::read_to_string(options("Copy")).unwrap(), "gamma 40");
        copy_storage(data, "", "Copy").unwrap();
        assert_eq!(fs::read_to_string(options("Copy")).unwrap(), "gamma 40");
        assert!(copy_storage(data, "Gone", "Copy").is_err());

        // Rename and delete take it along.
        rename(data, "Copy", "Moved").unwrap();
        assert_eq!(fs::read_to_string(options("Moved")).unwrap(), "gamma 40");
        let moved = delete(data, "Moved").unwrap();
        assert!(
            moved
                .join("storage")
                .join("settings")
                .join("settings.xml")
                .is_file()
        );
    }

    #[test]
    fn a_cut_name_never_ends_in_a_dot() {
        let dir = tempfile::tempdir().unwrap();
        let long = format!("{}.{}", "a".repeat(35), "b".repeat(10));
        let name = free_name(dir.path(), &long);
        assert_eq!(name, "a".repeat(35));
        assert!(check_name(&name).is_ok());
    }

    #[test]
    fn free_names_count_up() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        assert_eq!(free_name(data, "LarpCity"), "LarpCity");
        create(data, "LarpCity", None).unwrap();
        create(data, "larpcity 2", None).unwrap();
        assert_eq!(free_name(data, "LarpCity"), "LarpCity 3");
    }
}
