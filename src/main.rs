use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use serde::Serialize;

#[derive(Debug, Parser)]
#[command(version, about = "Native evidence and scope gates for ZCode")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Handle one JSON hook request on stdin.
    Hook { event: String },
    /// Serve the scope tools using newline-delimited JSON-RPC on stdio.
    ScopeMcp,
    /// Validate a plugin source tree or an extracted platform package.
    Validate {
        #[arg(default_value = "plugin")]
        plugin_root: PathBuf,
        #[arg(long)]
        packaged: bool,
        #[arg(long)]
        json: bool,
    },
    /// Execution-level guard for the recognized attack tools.
    Guard(GuardArgs),
}

#[derive(Debug, Args)]
struct GuardArgs {
    /// Guard directory to skip when resolving the real tool (passed by the Windows shim).
    #[arg(long, hide = true)]
    guard_dir: Option<PathBuf>,
    #[command(subcommand)]
    action: GuardAction,
}

#[derive(Debug, Subcommand)]
enum GuardAction {
    /// Preview, or with --apply perform, the Windows guard installation.
    Install {
        #[arg(long)]
        apply: bool,
    },
    /// Preview, or with --apply perform, the Windows guard removal.
    Uninstall {
        #[arg(long)]
        apply: bool,
    },
    /// Report the Windows guard state.
    Status,
    /// Print the guarded tool names, one per line.
    List,
    /// Check and launch one guarded tool: `guard <name> -- <args...>`.
    #[command(external_subcommand)]
    Exec(Vec<OsString>),
}

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Mcp(#[from] oh_my_zcode::mcp::McpError),
    #[error(transparent)]
    Validation(#[from] oh_my_zcode::validator::ValidationError),
    #[error(transparent)]
    Guard(#[from] oh_my_zcode::guard::GuardError),
}

#[derive(Serialize)]
struct BlockResponse {
    decision: &'static str,
    reason: String,
}

fn hook(event: &str) -> Result<ExitCode, Error> {
    let mut input = Vec::new();
    io::stdin()
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut input)?;
    let result = if input.len() > 8 * 1024 * 1024 {
        Err("Hook request exceeds 8 MiB".to_owned())
    } else {
        oh_my_zcode::hook::run(event, &input).map_err(|error| error.to_string())
    };
    let output = match result {
        Ok(output) => output,
        Err(reason) => {
            writeln!(io::stderr(), "{reason}")?;
            Some(serde_json::to_string(&BlockResponse {
                decision: "block",
                reason,
            })?)
        }
    };
    if let Some(output) = output {
        io::stdout().write_all(output.as_bytes())?;
    }
    Ok(ExitCode::SUCCESS)
}

fn run(command: Command) -> Result<ExitCode, Error> {
    match command {
        Command::Hook { event } => hook(&event),
        Command::ScopeMcp => {
            oh_my_zcode::mcp::run()?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Validate {
            plugin_root,
            packaged,
            json,
        } => run_validate(&plugin_root, packaged, json),
        Command::Guard(args) => run_guard(args),
    }
}

fn run_validate(
    plugin_root: &std::path::Path,
    packaged: bool,
    json: bool,
) -> Result<ExitCode, Error> {
    let report = oh_my_zcode::validator::validate(plugin_root, packaged)?;
    let output = if json {
        serde_json::to_string_pretty(&report)?
    } else {
        report.to_string()
    };
    writeln!(io::stdout(), "{output}")?;
    Ok(if report.is_valid() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn run_guard(args: GuardArgs) -> Result<ExitCode, Error> {
    let mut stdout = io::stdout();
    match args.action {
        GuardAction::Install { apply } => oh_my_zcode::guard::run_install(apply, &mut stdout)?,
        GuardAction::Uninstall { apply } => oh_my_zcode::guard::run_uninstall(apply, &mut stdout)?,
        GuardAction::Status => oh_my_zcode::guard::run_status(&mut stdout)?,
        GuardAction::List => oh_my_zcode::guard::run_list(&mut stdout)?,
        GuardAction::Exec(raw) => run_guard_exec(&raw, args.guard_dir.as_deref()),
    }
    Ok(ExitCode::SUCCESS)
}

/// Run `guard <name> -- <args...>`, exiting with the guard's or the real tool's exact status.
fn run_guard_exec(raw: &[OsString], guard_dir: Option<&std::path::Path>) -> ! {
    let (Some(name), Some(separator)) = (raw.first(), raw.get(1)) else {
        let _ = writeln!(
            io::stderr(),
            "oh-my-zcode guard: usage: guard <name> -- <args...>"
        );
        std::process::exit(2);
    };
    let Some(name) = name.to_str().filter(|_| separator == "--") else {
        let _ = writeln!(
            io::stderr(),
            "oh-my-zcode guard: usage: guard <name> -- <args...>"
        );
        std::process::exit(2);
    };
    let rest = raw.get(2..).unwrap_or_default();
    std::process::exit(oh_my_zcode::guard::run_exec(name, rest, guard_dir))
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(status) => status,
        Err(error) => {
            let _ = writeln!(io::stderr(), "{error}");
            ExitCode::FAILURE
        }
    }
}
