//! Single source of truth for guarded attack-tool names and the own-server exception.

/// The twelve attack tools guarded by both the text scope gate and the execution-level guard.
pub const GUARDED_NAMES: &[&str] = &[
    "nuclei",
    "semgrep",
    "sqlmap",
    "nmap",
    "ffuf",
    "nikto",
    "naabu",
    "subfinder",
    "katana",
    "hydra",
    "zap-baseline",
    "zap.sh",
];

/// The plugin's own stdio MCP server command exempted from scope and stdin checks (decision H4).
/// Validated byte-for-byte against `plugin/.zcode-plugin/plugin.json` by `validator::manifest`.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct OwnServerException {
    pub key: &'static str,
    pub command: &'static str,
    pub args: &'static [&'static str],
}

/// The single manifest-declared server invocation exempted by the guard.
pub const OWN_SERVER_EXCEPTION: OwnServerException = OwnServerException {
    key: "semgrep",
    command: "semgrep",
    args: &["mcp"],
};

/// Return the canonical list of guarded tool names.
pub const fn guarded_names() -> &'static [&'static str] {
    GUARDED_NAMES
}

/// Return true if `name` (already normalized) is one of the guarded attack tools.
pub fn is_guarded(name: &str) -> bool {
    GUARDED_NAMES.contains(&name)
}

/// Normalize a tool name: ASCII-lowercase and strip a single trailing `.exe` suffix only.
/// Preserves dotted names such as `zap.sh` (`zap.sh.exe` -> `zap.sh`).
pub fn normalize_tool_name(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_plain_and_dotted_names_without_truncating() {
        assert_eq!(normalize_tool_name("nuclei.exe"), "nuclei");
        assert_eq!(normalize_tool_name("NUCLEI.EXE"), "nuclei");
        assert_eq!(normalize_tool_name("zap.sh.exe"), "zap.sh");
        assert_eq!(normalize_tool_name("zap.sh"), "zap.sh");
        assert_eq!(normalize_tool_name("ZAP-BASELINE.EXE"), "zap-baseline");
    }

    #[test]
    fn no_guarded_name_collides_with_guard_subcommands() {
        for reserved in ["install", "uninstall", "status", "list", "help"] {
            assert!(!is_guarded(reserved), "collision with {reserved}");
        }
    }
}
