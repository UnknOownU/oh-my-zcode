use std::{collections::BTreeMap, path::Path};

use serde::{Deserialize, de::IgnoredAny};

use super::{ValidationReport, files, marketplace, runtime};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    name: String,
    version: String,
    description: String,
    agents: String,
    commands: String,
    skills: String,
    hooks: Option<IgnoredAny>,
    mcp_servers: BTreeMap<String, Server>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Server {
    Stdio {
        command: String,
        #[serde(default)]
        args: Vec<String>,
    },
    Http {
        url: String,
    },
}

pub(super) fn check(
    root: &Path,
    packaged: bool,
    report: &mut ValidationReport,
) -> Option<runtime::Runtime> {
    report.check(
        !root.join(".claude-plugin").exists(),
        "only the .zcode-plugin manifest is supported",
    );
    let manifest = files::json::<Manifest>(&root.join(".zcode-plugin/plugin.json"), report)?;
    report.check(
        valid_name(&manifest.name),
        "plugin name must match [a-z0-9][a-z0-9._-]{0,127}",
    );
    report.check(
        !manifest.description.trim().is_empty(),
        "plugin description must not be empty",
    );
    report.check(
        valid_version(&manifest.version),
        "plugin version must contain three numeric components",
    );
    report.check(
        manifest.hooks.is_none(),
        "plugin manifest must not duplicate automatic hooks declaration",
    );
    for (field, directory) in [
        ("agents", &manifest.agents),
        ("commands", &manifest.commands),
        ("skills", &manifest.skills),
    ] {
        report.check(
            directory == field && root.join(directory).is_dir(),
            format!("manifest {field} must reference the {field}/ directory"),
        );
    }
    let selected = check_servers(root, &manifest.mcp_servers, packaged, report);
    marketplace::check(root, &manifest.name, &manifest.version, report);
    selected
}

fn valid_name(name: &str) -> bool {
    let Some(first) = name.bytes().next() else {
        return false;
    };
    name.len() <= 128
        && (first.is_ascii_lowercase() || first.is_ascii_digit())
        && name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte)
        })
}

fn valid_version(version: &str) -> bool {
    let parts = version.split('.').collect::<Vec<_>>();
    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.bytes().all(|byte| byte.is_ascii_digit())
                && (part.len() == 1 || !part.starts_with('0'))
        })
}

fn check_servers(
    root: &Path,
    servers: &BTreeMap<String, Server>,
    packaged: bool,
    report: &mut ValidationReport,
) -> Option<runtime::Runtime> {
    let expected = ["codegraph", "grep", "osv-scanner", "scope", "semgrep"];
    report.check(
        servers.keys().map(String::as_str).eq(expected),
        "MCP servers must be scope, semgrep, osv-scanner, grep and codegraph",
    );
    let selected = match servers.get("scope") {
        Some(Server::Stdio { command, args }) => runtime::parse(command, args, &["scope-mcp"]),
        Some(Server::Http { .. }) | None => None,
    };
    report.check(
        selected.is_some(),
        "mcpServers.scope: exact native or universal scope-mcp command required",
    );
    check_own_server(servers, report);
    for (name, server) in servers {
        match server {
            Server::Http { url } => {
                let valid = url::Url::parse(url).is_ok_and(|url| {
                    matches!(url.scheme(), "http" | "https") && url.host_str().is_some()
                });
                report.check(valid, format!("mcpServers.{name}: valid HTTP URL required"));
            }
            Server::Stdio { command, args } => {
                report.check(
                    !command.trim().is_empty(),
                    format!("mcpServers.{name}: command required"),
                );
                for target in std::iter::once(command).chain(args) {
                    files::reference(root, target, report, packaged);
                }
                if !command.contains("${ZCODE_PLUGIN_ROOT}") && !on_path(command) {
                    report.warnings.push(format!(
                        "mcpServers.{name}: prerequisite '{command}' not found on PATH"
                    ));
                }
            }
        }
    }
    runtime::check_package(root, selected, packaged, report);
    selected
}

/// The guard waives its checks for exactly this server launch, so the manifest must match it.
fn check_own_server(servers: &BTreeMap<String, Server>, report: &mut ValidationReport) {
    let exception = crate::guard::OWN_SERVER_EXCEPTION;
    let matches = match servers.get(exception.key) {
        Some(Server::Stdio { command, args }) => {
            command == exception.command
                && args
                    .iter()
                    .map(String::as_str)
                    .eq(exception.args.iter().copied())
        }
        Some(Server::Http { .. }) | None => false,
    };
    report.check(
        matches,
        format!(
            "mcpServers.{}: must match the guard's own-server exception `{} {}` byte for byte",
            exception.key,
            exception.command,
            exception.args.join(" ")
        ),
    );
}

pub(super) fn on_path(command: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|directory| {
        let target = directory.join(command);
        if target.is_file() {
            return true;
        }
        cfg!(windows)
            && ["exe", "cmd", "bat", "com"]
                .iter()
                .any(|extension| target.with_extension(extension).is_file())
    })
}
