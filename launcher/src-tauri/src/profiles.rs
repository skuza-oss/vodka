//! Save profiles: separate sets of game saves the player switches between
//! on the Play screen. The default profile is the title's own `saves`
//! folder (`<data>\7952987A\saves`), so existing saves stay where they
//! are; a named profile keeps its saves in `profiles\<name>\saves` beside
//! it. The game is told which one to use with `LARP_SAVE_PROFILE` (see
//! `larp_hle::runtime::Title::saves`). Settings and persistent local storage
//! are shared by every profile.
//!
//! Nothing here deletes saves: deleting a profile moves its folder to
//! `profiles-deleted\<name>-<time>`, where the player can still get it back.

use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;

use crate::pcsetup::{TITLE, story_slots};

/// Longest profile name, in characters.
pub const MAX_NAME: usize = 40;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// Empty for the default profile.
    pub name: String,
    /// Story save slots (`SARC*`).
    pub slots: usize,
    /// Newest save, seconds since 1970 (0 if none).
    pub newest: u64,
}

fn title_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(TITLE)
}

fn profiles_dir(data_dir: &Path) -> PathBuf {
    title_dir(data_dir).join("profiles")
}

/// The saves folder of profile `name` (empty: the default profile).
pub fn saves_dir(data_dir: &Path, name: &str) -> PathBuf {
    if name.is_empty() {
        title_dir(data_dir).join("saves")
    } else {
        profiles_dir(data_dir).join(name).join("saves")
    }
}

/// `name` trimmed, if it can name a profile folder: the same rule as
/// `larp_hle::runtime::valid_save_profile`, which the game checks again.
pub fn check_name(name: &str) -> Result<String> {
    let name = name.trim();
    ensure!(!name.is_empty(), "Give the profile a name");
    ensure!(
        name.chars().count() <= MAX_NAME,
        "Profile names can be at most {MAX_NAME} characters"
    );
    ensure!(
        name.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.')),
        "Use letters, digits, spaces, - _ and . in profile names"
    );
    ensure!(
        !name.starts_with('.') && !name.ends_with('.'),
        "Profile names cannot start or end with a dot"
    );
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    ensure!(!reserved, "Windows reserves the name {name}; pick another");
    ensure!(
        !name.eq_ignore_ascii_case("default"),
        "\"Default\" is the built-in profile; pick another name"
    );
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
            Profile {
                name,
                slots,
                newest,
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

pub(crate) fn copy_tree(from: &Path, to: &Path) -> Result<u64> {
    fs::create_dir_all(to)?;
    let mut copied = 0;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copied += copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
            copied += 1;
        }
    }
    Ok(copied)
}

/// Makes profile `name`: empty, or with a copy of `copy_from`'s saves (empty
/// for the default profile). Returns the checked name.
pub fn create(data_dir: &Path, name: &str, copy_from: Option<&str>) -> Result<String> {
    let name = check_name(name)?;
    ensure_free(data_dir, &name)?;
    let to = saves_dir(data_dir, &name);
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
        }
        None => fs::create_dir_all(&to).with_context(|| format!("Creating {}", to.display()))?,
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
    let base = base.trim();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(saves: &Path, file: &str) {
        let dir = saves.join("user").join("container");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(file), b"save").unwrap();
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
        assert_eq!(
            list(data),
            vec![Profile {
                name: String::new(),
                slots: 1,
                newest: list(data)[0].newest
            }]
        );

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
        assert!(
            moved
                .join("saves")
                .join("user")
                .join("container")
                .join("SARC1")
                .is_file()
        );
        assert!(delete(data, "").is_err());
        assert!(saves_dir(data, "").parent().unwrap().is_dir());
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
