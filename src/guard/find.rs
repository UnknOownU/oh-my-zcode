//! Resolve the next real executable on `PATH`, skipping the guard directory by identity.
//!
//! Compiled into both the plugin library and the Windows shim (`src/guard_shim.rs`), so the two
//! resolve the real tool by one rule.

use std::env;
#[cfg(windows)]
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(windows)]
const LAUNCHABLE_EXTS: &[&str] = &[".com", ".exe", ".bat", ".cmd"];

/// Marker written into every installed guard directory (`guard-state.json`).
pub(crate) const STATE_FILE: &str = "guard-state.json";

/// True when `a` and `b` denote the same directory on disk (filesystem identity, then canonical).
pub(super) fn same_dir(a: &Path, b: &Path) -> bool {
    if let (Ok(id_a), Ok(id_b)) = (file_id::get_file_id(a), file_id::get_file_id(b)) {
        return id_a == id_b;
    }
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

/// Find the first executable matching `name` on `PATH` outside `skip_dirs`.
pub(super) fn find_next_on_path(name: &str, skip_dirs: &[PathBuf]) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    let dirs: Vec<PathBuf> = env::split_paths(&path_var).collect();
    find_in_dirs(name, &dirs, skip_dirs)
}

/// True when `dir` is a guard directory of any installation: it holds a `guard-state.json`.
fn is_guard_dir(dir: &Path) -> bool {
    dir.join(STATE_FILE).is_file()
}

/// Find the first executable matching `name` in `dirs`, skipping every guard directory and any
/// directory matching `skip_dirs`, so two guard directories on `PATH` never launch each other.
pub(super) fn find_in_dirs(name: &str, dirs: &[PathBuf], skip_dirs: &[PathBuf]) -> Option<PathBuf> {
    for dir in dirs {
        if dir.as_os_str().is_empty()
            || is_guard_dir(dir)
            || skip_dirs.iter().any(|skip| same_dir(dir, skip))
        {
            continue;
        }
        if let Some(found) = find_in_dir(dir, name) {
            return Some(found);
        }
    }
    None
}

#[cfg(windows)]
fn find_in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    let lower = name.to_ascii_lowercase();
    if LAUNCHABLE_EXTS.iter().any(|ext| lower.ends_with(ext)) {
        let exact = dir.join(name);
        if exact.is_file() {
            return Some(exact);
        }
    }
    for ext in launchable_pathext() {
        let mut candidate_name = OsString::from(name);
        candidate_name.push(&ext);
        let candidate = dir.join(candidate_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(windows)]
fn launchable_pathext() -> Vec<String> {
    let raw = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned());
    let mut exts: Vec<String> = raw
        .split(';')
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .filter(|ext| LAUNCHABLE_EXTS.contains(&ext.as_str()))
        .collect();
    if exts.is_empty() {
        exts = LAUNCHABLE_EXTS.iter().map(|s| (*s).to_owned()).collect();
    }
    exts
}

#[cfg(not(windows))]
fn find_in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let candidate = dir.join(name);
    let meta = fs::metadata(&candidate).ok()?;
    (meta.is_file() && (meta.permissions().mode() & 0o111 != 0)).then_some(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_guard_dir_even_via_dotdot_spelling() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let guard = tmp.path().join("guard");
        let sibling = tmp.path().join("x");
        let real = tmp.path().join("real");
        fs::create_dir_all(&guard).expect("guard dir");
        fs::create_dir_all(&sibling).expect("sibling dir");
        fs::create_dir_all(&real).expect("real dir");
        let name = if cfg!(windows) {
            "zap.sh.exe"
        } else {
            "zap.sh"
        };
        let guard_bin = guard.join(name);
        let real_bin = real.join(name);
        fs::write(&guard_bin, b"guard").expect("write guard");
        fs::write(&real_bin, b"real").expect("write real");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&guard_bin, fs::Permissions::from_mode(0o755)).expect("chmod");
            fs::set_permissions(&real_bin, fs::Permissions::from_mode(0o755)).expect("chmod");
        }
        let dotdot = sibling.join("..").join("guard");
        let dirs = vec![dotdot, guard.clone(), real];
        let found = find_in_dirs("zap.sh", &dirs, &[guard]).expect("found real");
        assert_eq!(found, real_bin);
    }
}
