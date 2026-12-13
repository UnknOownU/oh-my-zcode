//! Guard uninstall command (`guard uninstall [--apply]`, decisions G1/H1, H2, I.7, I.15).

use super::GuardError;
use std::io::Write;

#[cfg(windows)]
use super::platform::PathStore;
#[cfg(windows)]
use super::{names, path_edit, platform, record, state};
#[cfg(windows)]
use std::collections::BTreeSet;
#[cfg(windows)]
use std::fs;
#[cfg(windows)]
use std::io;
#[cfg(windows)]
use std::path::Path;

pub(super) fn run_uninstall(apply: bool, out: &mut impl Write) -> Result<(), GuardError> {
    #[cfg(not(windows))]
    {
        let _ = (apply, out);
        Err(GuardError::UnsupportedPlatform)
    }
    #[cfg(windows)]
    {
        uninstall_for(
            &std::env::current_exe()?,
            apply,
            &mut platform::RegistryPath,
            out,
        )
    }
}

/// Preview or perform the uninstall for the plugin binary `exe`, editing the user `PATH` in `store`.
#[cfg(windows)]
pub fn uninstall_for(
    exe: &Path,
    apply: bool,
    store: &mut impl PathStore,
    out: &mut impl Write,
) -> Result<(), GuardError> {
    let layout = record::locate_installed_plugin(exe)?;
    let path_change = store.read()?.map(|p| {
        let (updated, changed) = path_edit::remove_dir(&p.raw, &layout.guard_dir);
        (p.kind, updated, changed)
    });
    let changed = path_change.as_ref().is_some_and(|c| c.2);
    write_uninstall_summary(out, &layout, changed)?;
    if !apply {
        writeln!(
            out,
            "\nDry run only — no files or registry entries were modified.\nRun with `--apply` to uninstall."
        )?;
        return Ok(());
    }
    apply_uninstall(&layout.guard_dir, path_change, store, out)
}

#[cfg(windows)]
fn write_uninstall_summary(
    out: &mut impl Write,
    layout: &record::InstalledLayout,
    path_changed: bool,
) -> io::Result<()> {
    writeln!(out, "Plugin id      : {}", layout.plugin_id)?;
    writeln!(
        out,
        "Guard directory: {} (exists={})",
        layout.guard_dir.display(),
        layout.guard_dir.is_dir()
    )?;
    writeln!(
        out,
        "Registry PATH  : remove entry (changed={path_changed})"
    )
}

#[cfg(windows)]
fn apply_uninstall(
    guard_dir: &Path,
    path_change: Option<(platform::PathKind, String, bool)>,
    store: &mut impl PathStore,
    out: &mut impl Write,
) -> Result<(), GuardError> {
    if let Some((kind, updated, true)) = path_change {
        store.write(&platform::UserPath { kind, raw: updated })?;
    }
    let remaining = remove_owned_files(guard_dir, out)?;
    if remaining.is_empty() {
        writeln!(
            out,
            "Uninstalled execution guard. Fully quit and relaunch ZCode so new sessions pick up the updated PATH."
        )?;
    } else {
        writeln!(
            out,
            "The PATH entry is removed, but these files are in use and remain in {}: {}. They go once ZCode is fully quit: then re-run `guard uninstall --apply` or delete them by hand.",
            guard_dir.display(),
            remaining.join(", ")
        )?;
    }
    Ok(())
}

/// Remove the shims and marker this plugin owns; returns the files that remain in use. The
/// `PATH` backup is the owner's recovery copy and is kept.
#[cfg(windows)]
fn remove_owned_files(guard_dir: &Path, out: &mut impl Write) -> io::Result<Vec<String>> {
    if !guard_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut remaining = state::sweep_set_aside(guard_dir)?;
    let mut owned: BTreeSet<String> = names::GUARDED_NAMES
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    if let Some(marker) = state::read_state(&guard_dir.join(state::STATE_FILE)) {
        owned.extend(marker.names);
    }
    for name in &owned {
        remaining.extend(state::remove_or_set_aside(
            &guard_dir.join(format!("{name}.exe")),
        ));
    }
    remaining.extend(state::remove_or_set_aside(
        &guard_dir.join(state::STATE_FILE),
    ));
    let kept = report_kept_files(guard_dir, &owned, out)?;
    if remaining.is_empty() && !kept {
        fs::remove_dir(guard_dir)?;
    }
    Ok(remaining)
}

/// Report the kept `PATH` backup and any foreign files; returns true when either remains.
#[cfg(windows)]
fn report_kept_files(
    guard_dir: &Path,
    owned: &BTreeSet<String>,
    out: &mut impl Write,
) -> io::Result<bool> {
    let backup = guard_dir.join(state::BACKUP_FILE);
    if backup.is_file() {
        writeln!(
            out,
            "Kept the PATH backup for manual recovery: {}",
            backup.display()
        )?;
    }
    let expected = state::expected_guard_files(&owned.iter().cloned().collect::<Vec<_>>());
    let leftovers = state::unexpected_files(guard_dir, &expected)?;
    if !leftovers.is_empty() {
        writeln!(
            out,
            "Warning: unexpected files are not owned by the guard and were left: {}",
            leftovers.join(", ")
        )?;
    }
    Ok(backup.is_file() || !leftovers.is_empty())
}
