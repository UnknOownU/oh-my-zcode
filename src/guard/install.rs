//! Guard install command (`guard install [--apply]`, decisions G1/H1, H2, H7, I.1-I.5).

use super::GuardError;
use std::io::Write;

#[cfg(windows)]
use super::platform::PathStore;
#[cfg(windows)]
use super::{names, path_edit, platform, record, state};
#[cfg(windows)]
use std::fs;
#[cfg(windows)]
use std::io;
#[cfg(windows)]
use std::path::Path;

pub(super) fn run_install(apply: bool, out: &mut impl Write) -> Result<(), GuardError> {
    #[cfg(not(windows))]
    {
        let _ = (apply, out);
        Err(GuardError::UnsupportedPlatform)
    }
    #[cfg(windows)]
    {
        install_for(
            &std::env::current_exe()?,
            apply,
            &mut platform::RegistryPath,
            out,
        )
    }
}

#[cfg(windows)]
struct InstallPlan {
    layout: record::InstalledLayout,
    shim_bytes: Vec<u8>,
    shim_digest: String,
    current_path: Option<platform::UserPath>,
    kind: platform::PathKind,
    new_raw: String,
    already_at: Option<usize>,
}

#[cfg(windows)]
fn build_install_plan(exe: &Path, store: &mut impl PathStore) -> Result<InstallPlan, GuardError> {
    let layout = record::locate_installed_plugin(exe)?;
    if !layout.shim_template.is_file() {
        return Err(GuardError::MissingShimTemplate(layout.shim_template));
    }
    let shim_bytes = fs::read(&layout.shim_template)?;
    let shim_digest = state::sha256_bytes(&shim_bytes);
    let current_path = store.read()?;
    let kind = current_path
        .as_ref()
        .map_or(platform::PathKind::ExpandSz, |p| p.kind);
    let new_raw = path_edit::prepend_dir(
        current_path.as_ref().map(|p| p.raw.as_str()),
        &layout.guard_dir,
    );
    let already_at = current_path
        .as_ref()
        .and_then(|p| path_edit::contains_dir(&p.raw, &layout.guard_dir));
    Ok(InstallPlan {
        layout,
        shim_bytes,
        shim_digest,
        current_path,
        kind,
        new_raw,
        already_at,
    })
}

/// Preview or perform the install for the plugin binary `exe`, editing the user `PATH` in `store`.
#[cfg(windows)]
pub fn install_for(
    exe: &Path,
    apply: bool,
    store: &mut impl PathStore,
    out: &mut impl Write,
) -> Result<(), GuardError> {
    let plan = build_install_plan(exe, store)?;
    write_install_summary(out, &plan)?;
    if !apply {
        writeln!(
            out,
            "\nDry run only — no files or registry entries were modified.\nRun with `--apply` to install."
        )?;
        return Ok(());
    }
    apply_install(&plan, store, out)?;
    write_install_done(out, exe, &plan.layout.guard_dir)?;
    Ok(())
}

#[cfg(windows)]
fn write_install_summary(out: &mut impl Write, plan: &InstallPlan) -> io::Result<()> {
    writeln!(out, "Plugin id      : {}", plan.layout.plugin_id)?;
    writeln!(
        out,
        "Install path   : {}",
        plan.layout.install_root.display()
    )?;
    writeln!(
        out,
        "Shim template  : {} (sha256={})",
        plan.layout.shim_template.display(),
        plan.shim_digest
    )?;
    writeln!(out, "Guard directory: {}", plan.layout.guard_dir.display())?;
    writeln!(
        out,
        "Guarded tools  : {} ({})",
        names::GUARDED_NAMES.len(),
        names::GUARDED_NAMES.join(", ")
    )?;
    writeln!(
        out,
        "Registry key   : HKCU\\Environment\\Path (kind={}, current position={:?} -> position 1)",
        plan.kind.as_str(),
        plan.already_at
    )
}

#[cfg(windows)]
fn write_install_done(out: &mut impl Write, exe: &Path, guard_dir: &Path) -> io::Result<()> {
    writeln!(
        out,
        "\nInstalled {} shims into {}.",
        names::GUARDED_NAMES.len(),
        guard_dir.display()
    )?;
    writeln!(out, "Check state: \"{}\" guard status", exe.display())?;
    writeln!(
        out,
        "Important: fully quit and relaunch ZCode (from the tray menu on Windows) and start a new session so the Bash tool loads the updated PATH."
    )
}

/// Every shim is written before the marker and the `PATH` entry, so a failure leaves no marker
/// and no `PATH` entry pointing at a partial guard directory.
#[cfg(windows)]
fn apply_install(
    plan: &InstallPlan,
    store: &mut impl PathStore,
    out: &mut impl Write,
) -> Result<(), GuardError> {
    let guard_dir = &plan.layout.guard_dir;
    fs::create_dir_all(guard_dir)?;
    let mut in_use = state::sweep_set_aside(guard_dir)?;
    write_backup_once(guard_dir, plan.current_path.as_ref(), plan.already_at)?;
    for tool in names::GUARDED_NAMES {
        let shim = guard_dir.join(format!("{tool}.exe"));
        in_use.extend(state::write_replacing(&shim, &plan.shim_bytes)?);
    }
    in_use.extend(remove_retired(guard_dir));
    write_marker(plan)?;
    store.write(&platform::UserPath {
        kind: plan.kind,
        raw: plan.new_raw.clone(),
    })?;
    if !in_use.is_empty() {
        writeln!(
            out,
            "In use, renamed aside and left in {}: {}. They are deleted by the next `guard install --apply` or `guard uninstall --apply` once ZCode is fully quit.",
            guard_dir.display(),
            in_use.join(", ")
        )?;
    }
    Ok(())
}

/// Remove shims of names the previous marker guarded and this version no longer does.
#[cfg(windows)]
fn remove_retired(guard_dir: &Path) -> Vec<String> {
    state::read_state(&guard_dir.join(state::STATE_FILE))
        .map(|s| s.names)
        .unwrap_or_default()
        .iter()
        .filter(|old| !names::is_guarded(old))
        .filter_map(|old| state::remove_or_set_aside(&guard_dir.join(format!("{old}.exe"))))
        .collect()
}

#[cfg(windows)]
fn write_marker(plan: &InstallPlan) -> Result<(), GuardError> {
    let guard_dir = &plan.layout.guard_dir;
    let marker = state::GuardState {
        schema: state::STATE_SCHEMA.to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        plugin_id: plan.layout.plugin_id.clone(),
        shim_sha256: plan.shim_digest.clone(),
        names: names::GUARDED_NAMES
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
    };
    fs::write(
        guard_dir.join(state::STATE_FILE),
        serde_json::to_vec_pretty(&marker)?,
    )?;
    Ok(())
}

#[cfg(windows)]
fn write_backup_once(
    guard_dir: &Path,
    current_path: Option<&platform::UserPath>,
    already_at: Option<usize>,
) -> Result<(), GuardError> {
    let backup_path = guard_dir.join(state::BACKUP_FILE);
    if backup_path.exists() || already_at.is_some() {
        return Ok(());
    }
    let backup = state::PathBackup {
        saved_at: jiff::Timestamp::now().to_string(),
        registry_key: "HKCU\\Environment".to_owned(),
        value_name: "Path".to_owned(),
        kind: current_path.map_or_else(|| "ABSENT".to_owned(), |p| p.kind.as_str().to_owned()),
        raw_value: current_path.map(|p| p.raw.clone()),
    };
    fs::write(&backup_path, serde_json::to_vec_pretty(&backup)?)?;
    Ok(())
}
