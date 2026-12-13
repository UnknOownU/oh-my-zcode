//! Guard installation marker, PATH backup schema, file-inventory checks, and `SessionStart` notice.

use super::{names, path_edit};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

#[cfg(windows)]
use super::{platform, record};
#[cfg(windows)]
use std::path::PathBuf;

pub const STATE_FILE: &str = super::find::STATE_FILE;
/// Mark of a file renamed aside because Windows kept it in use (a running shim): `<file>.old-<n>`.
const ASIDE_MARK: &str = ".old-";
pub const BACKUP_FILE: &str = "path-backup.json";
pub(super) const STATE_SCHEMA: &str = "oh-my-zcode/guard-state/v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuardState {
    pub schema: String,
    pub version: String,
    pub plugin_id: String,
    pub shim_sha256: String,
    pub names: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PathBackup {
    pub saved_at: String,
    pub registry_key: String,
    pub value_name: String,
    pub kind: String,
    pub raw_value: Option<String>,
}

/// Pure check behind the `SessionStart` notice (H7): returns `None` when the guard directory
/// exists, its marker matches this plugin version and guarded name set, `user_path` holds it,
/// and every guarded `<name>.exe` is present with the marker's shim digest.
pub fn session_notice_for(
    guard_dir: &Path,
    exe: &Path,
    user_path_raw: Option<&str>,
) -> Option<String> {
    let exe_display = exe.display();
    let Some(state) = current_state(guard_dir, user_path_raw) else {
        return Some(format!(
            "GUARD oh-my-zcode: Windows execution guard is absent or out of date — preview with `\"{exe_display}\" guard install` or install with `\"{exe_display}\" guard install --apply`, then fully quit and relaunch ZCode."
        ));
    };
    let damaged = damaged_shims(guard_dir, &state);
    if damaged.is_empty() {
        return None;
    }
    let states: Vec<String> = damaged
        .iter()
        .map(|(name, fault)| format!("{name}.exe {fault}"))
        .collect();
    let tools: Vec<&str> = damaged.iter().map(|(name, _)| *name).collect();
    Some(format!(
        "GUARD oh-my-zcode: Windows execution guard shims missing or altered: {}. An antivirus may have removed or changed them. Bare-name launches of {} are not intercepted until the guard is reinstalled with `\"{exe_display}\" guard install --apply`, then fully quit and relaunch ZCode.",
        states.join(", "),
        tools.join(", ")
    ))
}

/// The marker of an installed, current guard whose directory is on `user_path`, if any.
fn current_state(guard_dir: &Path, user_path_raw: Option<&str>) -> Option<GuardState> {
    let state = read_state(&guard_dir.join(STATE_FILE)).filter(|state| {
        state.schema == STATE_SCHEMA
            && state.version == env!("CARGO_PKG_VERSION")
            && state
                .names
                .iter()
                .map(String::as_str)
                .eq(names::GUARDED_NAMES.iter().copied())
    })?;
    let path_ok =
        user_path_raw.is_some_and(|raw| path_edit::contains_dir(raw, guard_dir).is_some());
    (guard_dir.is_dir() && path_ok).then_some(state)
}

/// Guarded names whose `<name>.exe` is missing, unreadable, or differs from the marker's digest.
fn damaged_shims<'a>(guard_dir: &Path, state: &'a GuardState) -> Vec<(&'a str, &'static str)> {
    state
        .names
        .iter()
        .filter_map(|name| {
            let fault = match fs::read(guard_dir.join(format!("{name}.exe"))) {
                Ok(bytes) if sha256_bytes(&bytes) == state.shim_sha256 => return None,
                Ok(_) => "altered",
                Err(error) if error.kind() == io::ErrorKind::NotFound => "missing",
                Err(_) => "unreadable",
            };
            Some((name.as_str(), fault))
        })
        .collect()
}

/// Check guard freshness for `hook session_start`. Off Windows, always returns `None` (H7).
pub fn session_notice() -> Option<String> {
    #[cfg(not(windows))]
    {
        None
    }
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().ok()?;
        let guard_dir = match std::env::var_os("ZCODE_PLUGIN_DATA") {
            Some(dir) if !dir.is_empty() => PathBuf::from(dir).join("guard"),
            _ => record::locate_installed_plugin(&exe).ok()?.guard_dir,
        };
        let user_path = platform::read_user_path().ok().flatten().map(|p| p.raw);
        session_notice_for(&guard_dir, &exe, user_path.as_deref())
    }
}

pub(super) fn read_state(path: &Path) -> Option<GuardState> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub(super) fn sha256_bytes(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn expected_guard_files(names_list: &[String]) -> BTreeSet<String> {
    let mut allowed: BTreeSet<String> = names_list
        .iter()
        .map(|name| format!("{name}.exe").to_ascii_lowercase())
        .collect();
    allowed.insert(STATE_FILE.to_owned());
    allowed.insert(BACKUP_FILE.to_owned());
    allowed
}

/// Detect unexpected files in `guard_dir` (such as a stray `<name>.sh`, decision I.15).
pub fn unexpected_files(guard_dir: &Path, expected: &BTreeSet<String>) -> io::Result<Vec<String>> {
    let mut extras = Vec::new();
    if !guard_dir.is_dir() {
        return Ok(extras);
    }
    for entry in fs::read_dir(guard_dir)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if !expected.contains(&name.to_ascii_lowercase()) && !name.contains(ASIDE_MARK) {
            extras.push(name);
        }
    }
    extras.sort();
    Ok(extras)
}

/// Rename `path` to the first free `<file>.old-<n>` beside it. Windows cannot open a running
/// image for writing or delete it, but can rename it.
#[cfg(windows)]
fn set_aside(path: &Path) -> io::Result<PathBuf> {
    let name = path.file_name().unwrap_or_default();
    for n in 1..=999 {
        let mut aside = name.to_os_string();
        aside.push(format!("{ASIDE_MARK}{n}"));
        let target = path.with_file_name(aside);
        if !target.exists() {
            fs::rename(path, &target)?;
            return Ok(target);
        }
    }
    Err(io::Error::other(format!(
        "no free set-aside name for {}",
        path.display()
    )))
}

#[cfg(windows)]
fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Write `bytes` to `path`. When the old file is in use, rename it aside and write again;
/// returns the set-aside file name.
#[cfg(windows)]
pub(super) fn write_replacing(path: &Path, bytes: &[u8]) -> io::Result<Option<String>> {
    match fs::write(path, bytes) {
        Ok(()) => Ok(None),
        Err(_) if path.is_file() => {
            let aside = set_aside(path)?;
            fs::write(path, bytes)?;
            Ok(Some(file_name(&aside)))
        }
        Err(error) => Err(error),
    }
}

/// Remove `path`. When it is in use, rename it aside; returns the name of the file that remains.
#[cfg(windows)]
pub(super) fn remove_or_set_aside(path: &Path) -> Option<String> {
    match fs::remove_file(path) {
        Ok(()) => None,
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(_) => Some(set_aside(path).map_or_else(|_| file_name(path), |aside| file_name(&aside))),
    }
}

/// Delete every set-aside file in `guard_dir`; returns the names still in use.
#[cfg(windows)]
pub(super) fn sweep_set_aside(guard_dir: &Path) -> io::Result<Vec<String>> {
    let mut remaining = Vec::new();
    if !guard_dir.is_dir() {
        return Ok(remaining);
    }
    for entry in fs::read_dir(guard_dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.contains(ASIDE_MARK) && fs::remove_file(entry.path()).is_err() {
            remaining.push(name);
        }
    }
    remaining.sort();
    Ok(remaining)
}
