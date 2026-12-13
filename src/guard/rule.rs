//! Portable execution-level authorization rule (decisions H3, H4, H6, and the journal).

use super::{find, names, platform, record};
use crate::hook::{self, TargetError};
use crate::{scope, workspace};
use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

/// Exit status when the guard refuses a launch (unarmed, target grammar, or stdin pipe/file).
pub const EXIT_REFUSED: i32 = 3;
/// Exit status when an authorized launch finds no real executable further down `PATH`.
pub const EXIT_NOT_FOUND: i32 = 4;
/// Exit status reserved for the shim when the host record is unreadable or plugin binary missing.
pub const EXIT_RECORD_ERROR: i32 = 5;

/// Second line of every armed refusal (decisions H6(2) and H6(3)).
pub const ARMED_REFUSAL_LINE2: &str =
    "Guarded by oh-my-zcode: the scope armed for this project does not cover that launch.";

/// Decision of the pure guard rule before `PATH` resolution and process launch.
#[derive(Debug)]
pub enum Decision {
    InvalidTool(String),
    Allow {
        own_server: bool,
    },
    RefuseUnarmed {
        tool: String,
        journal_reason: String,
    },
    RefuseNoGrammar {
        tool: String,
    },
    RefuseArmed {
        tool: String,
        reason: String,
    },
}

/// Format the H6(1) unarmed refusal line for `name`.
pub fn format_unarmed_refusal(name: &str) -> String {
    format!(
        "{name} is guarded by oh-my-zcode: it runs only inside an armed security scope. Arm it by running /ohmy-redteam <target> in a ZCode session for this project; the scope lasts 60 minutes. Do not go around this guard by a path or a changed PATH."
    )
}

/// Format the refusal for a tool the scope gate has no target grammar for (refused armed or not).
pub fn format_no_grammar_refusal(name: &str) -> String {
    format!(
        "{name} is guarded by oh-my-zcode: the scope gate has no target grammar for it, so it does not run while the guard is installed, armed or not. Do not go around this guard by a path or a changed PATH."
    )
}

/// Format the H6(2) / H6(3) two-line armed refusal from the text gate's `TargetError`.
pub fn format_armed_refusal(reason: &str) -> String {
    format!("Scope gate: {reason}\n{ARMED_REFUSAL_LINE2}")
}

/// Pure rule evaluation in strict H3 order: own-server exception -> (a) scope -> (b) argv -> (c) stdin.
pub fn evaluate(name: &str, args: &[OsString], cwd: &Path, stdin_redirected: bool) -> Decision {
    let tool = names::normalize_tool_name(name);
    if !names::is_guarded(&tool) {
        return Decision::InvalidTool(tool);
    }
    if matches_own_server(&tool, args) {
        return Decision::Allow { own_server: true };
    }
    if !hook::has_target_grammar(&tool) {
        return Decision::RefuseNoGrammar { tool };
    }
    let scope = match load_scope(cwd) {
        Ok(Some(scope)) => scope,
        Ok(None) => {
            return Decision::RefuseUnarmed {
                tool,
                journal_reason: "no valid active_scope.json: scope absent, invalid or expired"
                    .to_owned(),
            };
        }
        Err(reason) => {
            return Decision::RefuseUnarmed {
                tool,
                journal_reason: reason,
            };
        }
    };
    let Some(decoded) = decode_args(args) else {
        return Decision::RefuseArmed {
            tool,
            reason: TargetError::Unsupported("non-UTF-8 argument cannot be inspected").to_string(),
        };
    };
    if let Err(error) = hook::confine_guard(&scope, &tool, &decoded, false) {
        return Decision::RefuseArmed {
            tool,
            reason: error.to_string(),
        };
    }
    if stdin_redirected && let Err(error) = hook::confine_guard(&scope, &tool, &decoded, true) {
        return Decision::RefuseArmed {
            tool,
            reason: error.to_string(),
        };
    }
    Decision::Allow { own_server: false }
}

/// Execute the full guard check, journal under `ZCODE_SESSION_ID` when set, and launch the real tool.
pub fn run_exec(name: &str, args: &[OsString], guard_dir: Option<&Path>) -> i32 {
    let cwd = match env::current_dir() {
        Ok(dir) => dir,
        Err(err) => {
            eprintln!("oh-my-zcode guard: cannot determine working directory: {err}");
            return EXIT_REFUSED;
        }
    };
    let tool = names::normalize_tool_name(name);
    let command_text = format_command(&tool, args);
    let stdin_redirected = platform::stdin_is_pipe_or_file();
    match evaluate(name, args, &cwd, stdin_redirected) {
        Decision::InvalidTool(bad) => {
            eprintln!("oh-my-zcode guard: unknown guarded tool name '{bad}'");
            2
        }
        Decision::RefuseUnarmed {
            tool,
            journal_reason,
        } => {
            journal_refuse(&cwd, &tool, &journal_reason, &command_text);
            eprintln!("{}", format_unarmed_refusal(&tool));
            EXIT_REFUSED
        }
        Decision::RefuseNoGrammar { tool } => {
            journal_refuse(&cwd, &tool, "no target grammar", &command_text);
            eprintln!("{}", format_no_grammar_refusal(&tool));
            EXIT_REFUSED
        }
        Decision::RefuseArmed { tool, reason } => {
            journal_refuse(&cwd, &tool, &reason, &command_text);
            eprintln!("{}", format_armed_refusal(&reason));
            EXIT_REFUSED
        }
        Decision::Allow { .. } => launch_real(&Launch {
            cwd: &cwd,
            tool: &tool,
            args,
            command_text: &command_text,
            guard_dir,
        }),
    }
}

struct Launch<'a> {
    cwd: &'a Path,
    tool: &'a str,
    args: &'a [OsString],
    command_text: &'a str,
    guard_dir: Option<&'a Path>,
}

fn launch_real(launch: &Launch<'_>) -> i32 {
    let skip_dirs = collect_skip_dirs(launch.guard_dir);
    let Some(real) = find::find_next_on_path(launch.tool, &skip_dirs) else {
        let reason = format!("real tool not found on PATH: {}", launch.tool);
        journal_refuse(launch.cwd, launch.tool, &reason, launch.command_text);
        eprintln!("oh-my-zcode guard: {reason}");
        return EXIT_NOT_FOUND;
    };
    journal_pass(launch.cwd, launch.tool, launch.command_text);
    match Command::new(&real).args(launch.args).status() {
        Ok(status) => status.code().unwrap_or(1),
        Err(err) => {
            let reason = format!("failed to launch {}: {err}", real.display());
            journal_refuse(launch.cwd, launch.tool, &reason, launch.command_text);
            eprintln!("oh-my-zcode guard: {reason}");
            1
        }
    }
}

fn collect_skip_dirs(explicit: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = explicit {
        dirs.push(dir.to_path_buf());
    }
    if let Ok(exe) = env::current_exe()
        && let Ok(layout) = record::locate_installed_plugin(&exe)
    {
        dirs.push(layout.guard_dir);
    }
    dirs
}

fn matches_own_server(tool: &str, args: &[OsString]) -> bool {
    let exc = names::OWN_SERVER_EXCEPTION;
    tool == exc.command
        && args.len() == exc.args.len()
        && args.iter().zip(exc.args).all(|(a, b)| a == *b)
}

fn load_scope(cwd: &Path) -> Result<Option<scope::ValidatedScope>, String> {
    let root = workspace::resolve_read_root(cwd)
        .map_err(|err| format!("scope root cannot be resolved: {err}"))?
        .unwrap_or_else(|| cwd.to_path_buf());
    scope::read_scope(&root, SystemTime::now())
        .map_err(|err| format!("scope cannot be read: {err}"))
}

fn decode_args(args: &[OsString]) -> Option<Vec<String>> {
    args.iter()
        .map(|arg| arg.to_str().map(str::to_owned))
        .collect()
}

fn format_command(tool: &str, args: &[OsString]) -> String {
    let mut out = tool.to_owned();
    for arg in args {
        out.push(' ');
        out.push_str(&arg.to_string_lossy());
    }
    out
}

fn journal_pass(cwd: &Path, tool: &str, command: &str) {
    if let Ok(session_id) = env::var("ZCODE_SESSION_ID")
        && !session_id.is_empty()
    {
        hook::record_guard_pass(&session_id, cwd, tool, command);
    }
}

fn journal_refuse(cwd: &Path, tool: &str, reason: &str, command: &str) {
    if let Ok(session_id) = env::var("ZCODE_SESSION_ID")
        && !session_id.is_empty()
    {
        hook::record_guard_refuse(&session_id, cwd, tool, (reason, command));
    }
}
