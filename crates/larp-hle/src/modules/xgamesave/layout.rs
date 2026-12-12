//! On-disk save names and read-only version checks shared with the launcher's
//! import picker. Recovery, migration and cleanup stay in the runtime.

use std::path::{Path, PathBuf};

pub(super) const MANIFEST: &str = "manifest";
/// Readable part of a container's folder name, at most.
const READABLE: usize = 100;

/// `name` as a file name: letters, digits, `-` and `_` stay, every other
/// byte becomes `%XX`. The result never contains a dot.
pub(super) fn file_name(name: &str) -> String {
    name.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The name behind a file name from [`file_name`]; `None` for other files.
pub(super) fn decode(file: &str) -> Option<String> {
    if file.contains('.') {
        return None;
    }
    let mut out = Vec::new();
    let mut bytes = file.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}

/// The container's folder: its name made safe, cut short, then `~` and a
/// hash of the exact name (64-bit FNV-1a, stable across builds).
pub(super) fn container_dir(root: &Path, name: &str) -> PathBuf {
    let hash = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    let mut readable = file_name(name);
    readable.truncate(READABLE); // ASCII only
    root.join(format!("{readable}~{hash:016x}"))
}

/// The manifest: length-prefixed strings (u32 LE): container name, display
/// name, then each blob name.
pub(super) fn manifest(name: &str, display: &str, blobs: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    for s in [name, display].into_iter().chain(blobs.iter().copied()) {
        out.extend_from_slice(&(s.len() as u32).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    }
    out
}

pub(super) struct Manifest {
    pub name: String,
    pub display: String,
    pub blobs: Vec<String>,
}

fn parse_manifest(bytes: &[u8]) -> Option<Manifest> {
    let mut out = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let (len, tail) = rest.split_first_chunk::<4>()?;
        let len = u32::from_le_bytes(*len) as usize;
        out.push(String::from_utf8(tail.get(..len)?.to_vec()).ok()?);
        rest = &tail[len..];
    }
    let mut fields = out.into_iter();
    Some(Manifest {
        name: fields.next()?,
        display: fields.next()?,
        blobs: fields.collect(),
    })
}

pub(super) fn version_number(name: &str) -> Option<u64> {
    let digits = name.strip_prefix('v')?;
    if digits.is_empty() || digits.starts_with('0') || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Decode the manifest and check that it belongs to the enclosing container.
/// Each reader checks the numbered files with its own link policy.
pub(super) fn read_manifest(path: &Path) -> std::io::Result<Option<Manifest>> {
    let manifest = match std::fs::read(path.join(MANIFEST)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let Some(names) = parse_manifest(&manifest) else {
        return Ok(None);
    };
    let expected = container_dir(Path::new(""), &names.name);
    let actual = path.parent().and_then(Path::file_name);
    if !actual
        .zip(expected.file_name())
        .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
    {
        return Ok(None);
    }
    Ok(Some(names))
}

/// A torn manifest, a different container or a missing blob permits an older version.
pub(super) fn complete_manifest(path: &Path) -> std::io::Result<Option<Manifest>> {
    let Some(names) = read_manifest(path)? else { return Ok(None) };
    let complete = (0..names.blobs.len()).try_fold(true, |ok, b| -> std::io::Result<bool> {
        match std::fs::metadata(path.join(b.to_string())) {
            Ok(m) => Ok(ok && m.is_file()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    })?;
    Ok(complete.then_some(names))
}
