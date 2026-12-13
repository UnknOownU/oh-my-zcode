//! Detailed execution-guard status diagnostic (`guard status`, decisions H7, I.2, I.3, I.4, I.15).

use super::GuardError;
use std::io::Write;

#[cfg(windows)]
use super::{find, names, path_edit, platform, record, state};
#[cfg(windows)]
use std::fs;
#[cfg(windows)]
use std::io;
#[cfg(windows)]
use std::path::{Path, PathBuf};

pub(super) fn run_status(out: &mut impl Write) -> Result<(), GuardError> {
    #[cfg(not(windows))]
    {
        let _ = out;
        Err(GuardError::UnsupportedPlatform)
    }
    #[cfg(windows)]
    {
        windows_status(out)
    }
}

#[cfg(windows)]
struct StatusSnapshot {
    layout: record::InstalledLayout,
    marker: Option<state::GuardState>,
    reg_kind: &'static str,
    reg_pos: Option<usize>,
    live_pos: Option<usize>,
    live_dirs: Vec<PathBuf>,
    extras: Vec<String>,
}

#[cfg(windows)]
fn collect_status() -> Result<StatusSnapshot, GuardError> {
    let exe = std::env::current_exe()?;
    let layout = record::locate_installed_plugin(&exe)?;
    let marker = state::read_state(&layout.guard_dir.join(state::STATE_FILE));
    let reg_path = platform::read_user_path()?;
    let reg_kind = reg_path.as_ref().map_or("ABSENT", |p| p.kind.as_str());
    let reg_pos = reg_path
        .as_ref()
        .and_then(|p| path_edit::contains_dir(&p.raw, &layout.guard_dir));
    let live_raw = std::env::var("PATH").unwrap_or_default();
    let live_pos = path_edit::contains_dir(&live_raw, &layout.guard_dir);
    let live_dirs: Vec<PathBuf> = std::env::split_paths(&live_raw).collect();
    let expected = state::expected_guard_files(
        &names::GUARDED_NAMES
            .iter()
            .map(|s| (*s).to_owned())
            .collect::<Vec<_>>(),
    );
    let extras = state::unexpected_files(&layout.guard_dir, &expected)?;
    Ok(StatusSnapshot {
        layout,
        marker,
        reg_kind,
        reg_pos,
        live_pos,
        live_dirs,
        extras,
    })
}

#[cfg(windows)]
fn windows_status(out: &mut impl Write) -> Result<(), GuardError> {
    let snap = collect_status()?;
    write_header(out, &snap)?;
    report_tools(
        out,
        &snap.layout.guard_dir,
        snap.marker.as_ref(),
        &snap.live_dirs,
    )?;
    Ok(())
}

#[cfg(windows)]
fn write_header(out: &mut impl Write, snap: &StatusSnapshot) -> io::Result<()> {
    writeln!(
        out,
        "Plugin id      : {} (version {})",
        snap.layout.plugin_id,
        env!("CARGO_PKG_VERSION")
    )?;
    writeln!(
        out,
        "Guard directory: {} (exists={})",
        snap.layout.guard_dir.display(),
        snap.layout.guard_dir.is_dir()
    )?;
    let marker_desc = snap.marker.as_ref().map_or_else(
        || "absent or unreadable".to_owned(),
        |s| format!("version={} names={}", s.version, s.names.len()),
    );
    writeln!(out, "Marker         : {marker_desc}")?;
    writeln!(
        out,
        "Registry PATH  : kind={} position={:?}",
        snap.reg_kind, snap.reg_pos
    )?;
    writeln!(out, "Process PATH   : position={:?}", snap.live_pos)?;
    if !snap.extras.is_empty() {
        writeln!(
            out,
            "Unexpected files in guard dir: {}",
            snap.extras.join(", ")
        )?;
    }
    Ok(())
}

#[cfg(windows)]
fn report_tools(
    out: &mut impl Write,
    guard_dir: &Path,
    marker: Option<&state::GuardState>,
    live_dirs: &[PathBuf],
) -> io::Result<()> {
    let skip = [guard_dir.to_path_buf()];
    let ahead: Vec<PathBuf> = live_dirs
        .iter()
        .take_while(|dir| !find::same_dir(dir, guard_dir))
        .cloned()
        .collect();
    for tool in names::GUARDED_NAMES {
        let shim = guard_dir.join(format!("{tool}.exe"));
        let shim_ok = shim.is_file()
            && marker.is_some_and(|s| {
                fs::read(&shim)
                    .ok()
                    .is_some_and(|bytes| state::sha256_bytes(&bytes) == s.shim_sha256)
            });
        let before = find::find_in_dirs(tool, &ahead, &[]);
        let behind = find::find_in_dirs(tool, live_dirs, &skip);
        writeln!(
            out,
            "  {tool:13} shim_ok={shim_ok} shadowed_ahead={} real_behind={}",
            before
                .as_ref()
                .map_or_else(|| "none".to_owned(), |p| p.display().to_string()),
            behind
                .as_ref()
                .map_or_else(|| "absent".to_owned(), |p| p.display().to_string()),
        )?;
    }
    Ok(())
}
