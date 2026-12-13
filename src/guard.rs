//! Execution-level guard for the twelve recognized attack tools (Windows shims + portable rule).

mod find;
mod install;
mod names;
mod path_edit;
mod platform;
mod record;
mod rule;
mod state;
mod status;
mod uninstall;

#[cfg(windows)]
pub use install::install_for;
pub use names::{
    GUARDED_NAMES, OWN_SERVER_EXCEPTION, OwnServerException, guarded_names, is_guarded,
    normalize_tool_name,
};
pub use path_edit::{contains_dir, prepend_dir, remove_dir};
#[cfg(windows)]
pub use platform::{PathKind, PathStore, RegistryPath, UserPath};
pub use rule::{
    ARMED_REFUSAL_LINE2, Decision, EXIT_NOT_FOUND, EXIT_RECORD_ERROR, EXIT_REFUSED, evaluate,
    format_armed_refusal, format_no_grammar_refusal, format_unarmed_refusal, run_exec,
};
pub use state::{
    BACKUP_FILE, GuardState, PathBackup, STATE_FILE, expected_guard_files, session_notice,
    session_notice_for, unexpected_files,
};
#[cfg(windows)]
pub use uninstall::uninstall_for;

use std::io::{self, Write};
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum GuardError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("oh-my-zcode guard: install/uninstall/status is only supported on Windows")]
    UnsupportedPlatform,
    #[error("oh-my-zcode guard: binary is not inside an installed ZCode plugin layout: {0}")]
    NotInstalledLayout(PathBuf),
    #[error("oh-my-zcode guard: cannot read the host's installed_plugins.json at {0}")]
    RecordUnreadable(PathBuf),
    #[error("oh-my-zcode guard: installed_plugins.json has no unique entry matching {0}")]
    InstallNotRegistered(PathBuf),
    #[error("oh-my-zcode guard: shim template missing beside binary at {0}")]
    MissingShimTemplate(PathBuf),
}

/// Print the canonical guarded tool names, one per line (`guard list`).
pub fn run_list(out: &mut impl Write) -> io::Result<()> {
    for name in GUARDED_NAMES {
        writeln!(out, "{name}")?;
    }
    Ok(())
}

/// Preview or install the Windows execution-level guards (`guard install [--apply]`).
pub fn run_install(apply: bool, out: &mut impl Write) -> Result<(), GuardError> {
    install::run_install(apply, out)
}

/// Preview or remove the Windows execution-level guards (`guard uninstall [--apply]`).
pub fn run_uninstall(apply: bool, out: &mut impl Write) -> Result<(), GuardError> {
    uninstall::run_uninstall(apply, out)
}

/// Print detailed guard status (`guard status`).
pub fn run_status(out: &mut impl Write) -> Result<(), GuardError> {
    status::run_status(out)
}
