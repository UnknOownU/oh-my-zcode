use std::{fs, path::Path};

use oh_my_zcode::validator::validate;
use tempfile::TempDir;

fn write(root: &Path, relative: &str, content: &str) -> std::io::Result<()> {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)
}

/// The fixture's agent: a real row of the rights table, without a shell.
const AGENT: &str = "agents/explorer.md";
/// The rights of the real agents the tests write, as their frontmatter states them.
const EXPLORER: &str = "tools: Read, Grep, Glob, TodoWrite\ndisallowedTools: Write, Edit\n";
const BUILDER: &str =
    "tools: Read, Grep, Glob, Bash, Write, Edit, WebFetch, WebSearch, TodoWrite\n";
const FINDING_VERIFIER: &str =
    "tools: Read, Grep, Glob, Bash, WebFetch, WebSearch, TodoWrite\ndisallowedTools: Write, Edit\n";

fn fixture() -> Result<TempDir, Box<dyn std::error::Error>> {
    let temp = TempDir::new()?;
    write(
        temp.path(),
        ".zcode-plugin/plugin.json",
        r#"{
      "name":"oh-my-zcode", "version":"3.0.0", "description":"Test plugin",
      "agents":"agents", "commands":"commands", "skills":"skills",
      "mcpServers":{
        "scope":{"type":"stdio","command":"${ZCODE_PLUGIN_ROOT}/bin/oh-my-zcode","args":["scope-mcp"]},
        "semgrep":{"type":"stdio","command":"semgrep","args":["mcp"]},
        "osv-scanner":{"type":"stdio","command":"osv-scanner","args":["experimental-mcp"]},
        "grep":{"type":"http","url":"https://mcp.grep.app"},
        "codegraph":{"type":"stdio","command":"node","args":["${ZCODE_PLUGIN_ROOT}/vendor/codegraph/node_modules/@colbymchenry/codegraph/npm-shim.js","serve","--mcp"]}
      }}"#,
    )?;
    write(
        temp.path(),
        "hooks/hooks.json",
        r#"{"hooks":{
      "SessionStart":[{"matcher":"startup|clear|compact","hooks":[{"type":"process","command":"${ZCODE_PLUGIN_ROOT}/bin/oh-my-zcode","args":["hook","session_start"],"timeoutMs":5000}]}],
      "PreToolUse":[{"matcher":"Bash","hooks":[{"type":"process","command":"${ZCODE_PLUGIN_ROOT}/bin/oh-my-zcode","args":["hook","scope"],"timeoutMs":5000,"onError":"deny"},{"type":"process","command":"${ZCODE_PLUGIN_ROOT}/bin/oh-my-zcode","args":["hook","proof_start"],"timeoutMs":5000}]},{"matcher":"Agent|Task","hooks":[{"type":"process","command":"${ZCODE_PLUGIN_ROOT}/bin/oh-my-zcode","args":["hook","dispatch"],"timeoutMs":5000,"onError":"deny"}]},{"matcher":"Write|Edit","hooks":[{"type":"process","command":"${ZCODE_PLUGIN_ROOT}/bin/oh-my-zcode","args":["hook","plan_gate"],"timeoutMs":5000,"onError":"deny"}]}],
      "PostToolUse":[{"matcher":"Bash","hooks":[{"type":"process","command":"${ZCODE_PLUGIN_ROOT}/bin/oh-my-zcode","args":["hook","evidence"],"timeoutMs":5000}]},{"matcher":"WebFetch|WebSearch|webReader|webSearchPrime|web_reader|web_search_prime","hooks":[{"type":"process","command":"${ZCODE_PLUGIN_ROOT}/bin/oh-my-zcode","args":["hook","sources"],"timeoutMs":5000}]}],
      "PostToolUseFailure":[{"matcher":"Bash","hooks":[{"type":"process","command":"${ZCODE_PLUGIN_ROOT}/bin/oh-my-zcode","args":["hook","evidence_failure"],"timeoutMs":5000}]}],
      "Stop":[{"hooks":[{"type":"process","command":"${ZCODE_PLUGIN_ROOT}/bin/oh-my-zcode","args":["hook","stop"],"timeoutMs":8000}]}],
      "UserPromptSubmit":[{"hooks":[{"type":"process","command":"${ZCODE_PLUGIN_ROOT}/bin/oh-my-zcode","args":["hook","keyword"],"timeoutMs":5000}]}]
    }}"#,
    )?;
    write(
        temp.path(),
        AGENT,
        "---\nname: explorer\ndescription: |\n  Maps the code.\n  Writes nothing.\nmodel: account:test/GLM-5.4\nthoughtLevel: max\ntools: Read, Grep, Glob, TodoWrite\ndisallowedTools: Write, Edit\nmaxTurns: 40\n---\nBody\n",
    )?;
    write(
        temp.path(),
        "commands/build.md",
        "---\ndescription: Build\n---\nBody\n",
    )?;
    write(
        temp.path(),
        "skills/build/SKILL.md",
        "---\nname: build\ndescription: Build\n---\nBody\n",
    )?;
    twins(temp.path())?;
    write(
        temp.path(),
        "README.md",
        "| | Agent | Role | Model / Effort |\n|---|---|---|---|\n| B | `explorer` | maps | `glm-5.4` / max |\n",
    )?;
    Ok(temp)
}

/// A twin pair of the fixture: a command that declares the skill of its own name, and the skill.
/// The command `build` and the skill `build` are not a pair: the command declares no skill.
fn twins(root: &Path) -> std::io::Result<()> {
    write(
        root,
        "commands/ohmy-plan.md",
        "---\ndescription: Plan\nskills: ohmy-plan\n---\n\nFollow the skill `ohmy-plan` with this request: $ARGUMENTS\n",
    )?;
    write(
        root,
        "skills/ohmy-plan/SKILL.md",
        "---\nname: ohmy-plan\ndescription: Plan\n---\nBody\n",
    )
}

#[test]
fn source_validation_accepts_multiline_yaml_and_compares_picker_model_ids()
-> Result<(), Box<dyn std::error::Error>> {
    // Given a source tree without compiled binaries and a full model picker identifier.
    let temp = fixture()?;
    // When the source tree is validated.
    let report = validate(temp.path(), false)?;
    // Then semantic routing agrees without requiring generated native artifacts.
    assert!(report.is_valid(), "{report}");
    Ok(())
}

#[test]
fn package_validation_rejects_missing_native_executable() -> Result<(), Box<dyn std::error::Error>>
{
    // Given a package whose runtime binary was omitted.
    let temp = fixture()?;
    // When package validation runs.
    let report = validate(temp.path(), true)?;
    // Then the missing binary fails the package contract.
    assert!(!report.is_valid());
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("bin/oh-my-zcode"))
    );
    Ok(())
}

#[test]
fn agent_validation_rejects_duplicate_yaml_keys() -> Result<(), Box<dyn std::error::Error>> {
    // Given ambiguous model routing in a duplicate YAML field.
    let temp = fixture()?;
    write(
        temp.path(),
        AGENT,
        "---\nname: explorer\ndescription: Build\nmodel: account:test/GLM-5.4\nmodel: account:test/GLM-4.7\n---\n",
    )?;
    // When agent metadata is parsed.
    let report = validate(temp.path(), false)?;
    // Then duplicate fields cannot silently override routing.
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("duplicate field"))
    );
    Ok(())
}

#[test]
fn agent_validation_rejects_bare_model_and_unknown_fields() -> Result<(), Box<dyn std::error::Error>>
{
    // Given unsupported metadata and a model without its provider.
    let temp = fixture()?;
    write(
        temp.path(),
        AGENT,
        "---\nname: explorer\ndescription: Build\nmodel: glm-5.4\nreasoningEffort: high\n---\n",
    )?;
    // When metadata is validated.
    let report = validate(temp.path(), false)?;
    // Then unknown agent fields fail rather than being silently ignored.
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("unknown field"))
    );
    Ok(())
}

#[test]
fn hooks_reject_async_gating() -> Result<(), Box<dyn std::error::Error>> {
    // Given a Stop hook configured asynchronously.
    let temp = fixture()?;
    let path = temp.path().join("hooks/hooks.json");
    let text = fs::read_to_string(&path)?
        .replace("\"timeoutMs\":8000", "\"timeoutMs\":8000,\"async\":true");
    fs::write(path, text)?;
    // When hooks are validated.
    let report = validate(temp.path(), false)?;
    // Then a hook that cannot block the conclusion is rejected.
    assert!(report.errors.iter().any(|error| error.contains("async")));
    Ok(())
}

#[test]
fn plugin_references_reject_parent_escape() -> Result<(), Box<dyn std::error::Error>> {
    // Given a hook command outside the plugin package.
    let temp = fixture()?;
    let path = temp.path().join("hooks/hooks.json");
    let text = fs::read_to_string(&path)?.replace("/bin/oh-my-zcode", "/../outside");
    fs::write(path, text)?;
    // When plugin references are checked.
    let report = validate(temp.path(), false)?;
    // Then path traversal is not accepted as a local dependency.
    assert!(report.errors.iter().any(|error| error.contains("escapes")));
    Ok(())
}

#[test]
fn validation_does_not_mutate_version_stamp() -> Result<(), Box<dyn std::error::Error>> {
    // Given an obsolete stamp belonging to an earlier validator.
    let temp = fixture()?;
    let plugin = temp.path().join("oh-my-zcode");
    fs::create_dir(&plugin)?;
    for entry in fs::read_dir(temp.path())? {
        let entry = entry?;
        if entry.path() != plugin {
            fs::rename(entry.path(), plugin.join(entry.file_name()))?;
        }
    }
    let stamp = temp.path().join(".version-stamp.json");
    write(temp.path(), ".version-stamp.json", "unchanged")?;
    let stamp_before = fs::metadata(&stamp)?.modified()?;
    // When current validation runs.
    let report = validate(&plugin, false)?;
    // Then validation remains read-only and the development version is unchanged.
    assert!(report.is_valid(), "{report}");
    assert_eq!(fs::read_to_string(&stamp)?, "unchanged");
    assert_eq!(fs::metadata(&stamp)?.modified()?, stamp_before);
    Ok(())
}

#[test]
fn obsolete_javascript_hook_is_rejected() -> Result<(), Box<dyn std::error::Error>> {
    let temp = fixture()?;
    let path = temp.path().join("hooks/hooks.json");
    let text = fs::read_to_string(&path)?.replace("${ZCODE_PLUGIN_ROOT}/bin/oh-my-zcode", "node");
    fs::write(path, text)?;
    let report = validate(temp.path(), false)?;
    assert!(!report.is_valid());
    Ok(())
}

#[test]
fn unsupported_native_handler_is_rejected() -> Result<(), Box<dyn std::error::Error>> {
    let temp = fixture()?;
    let path = temp.path().join("hooks/hooks.json");
    let text = fs::read_to_string(&path)?.replace("session_start", "unknown_handler");
    fs::write(path, text)?;
    let report = validate(temp.path(), false)?;
    assert!(!report.is_valid());
    Ok(())
}

#[test]
fn documented_model_drift_is_rejected() -> Result<(), Box<dyn std::error::Error>> {
    let temp = fixture()?;
    let path = temp.path().join("README.md");
    let text = fs::read_to_string(&path)?.replace("glm-5.4", "glm-4.7");
    fs::write(path, text)?;
    let report = validate(temp.path(), false)?;
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("routing drift"))
    );
    Ok(())
}

#[test]
fn native_executable_bytes_are_not_treated_as_utf8_content()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = fixture()?;
    fs::create_dir(temp.path().join("bin"))?;
    fs::write(temp.path().join("bin/oh-my-zcode"), [0xff, 0xfe, 0])?;
    let report = validate(temp.path(), true)?;
    assert!(report.is_valid(), "{report}");
    Ok(())
}

#[test]
fn own_server_exception_must_match_manifest_byte_for_byte() -> Result<(), Box<dyn std::error::Error>>
{
    // Given a manifest whose semgrep server no longer matches the guard's own-server exception.
    let temp = fixture()?;
    let path = temp.path().join(".zcode-plugin/plugin.json");
    let text = fs::read_to_string(&path)?.replace(
        r#""command":"semgrep","args":["mcp"]"#,
        r#""command":"semgrep","args":["scan"]"#,
    );
    fs::write(path, text)?;
    // When source validation runs.
    let report = validate(temp.path(), false)?;
    // Then the drift between the guard exception and the manifest is an error.
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("mcpServers.semgrep") && error.contains("own-server")),
        "own-server drift was accepted: {report}"
    );
    Ok(())
}

#[test]
fn packaged_native_windows_runtime_requires_guard_shim() -> Result<(), Box<dyn std::error::Error>> {
    // Given a native Windows package with its runtime but without the guard shim.
    let temp = fixture()?;
    for relative in [".zcode-plugin/plugin.json", "hooks/hooks.json"] {
        let path = temp.path().join(relative);
        let text =
            fs::read_to_string(&path)?.replace("/bin/oh-my-zcode\"", "/bin/oh-my-zcode.exe\"");
        fs::write(path, text)?;
    }
    fs::create_dir(temp.path().join("bin"))?;
    fs::write(temp.path().join("bin/oh-my-zcode.exe"), [0xff, 0xfe, 0])?;
    // When packaged validation runs.
    let missing = validate(temp.path(), true)?;
    // Then the omitted shim is reported, and shipping it satisfies the contract.
    assert!(
        missing
            .errors
            .iter()
            .any(|error| error.contains("bin/oh-my-zcode-guard.exe")),
        "missing guard shim was accepted: {missing}"
    );
    fs::write(
        temp.path().join("bin/oh-my-zcode-guard.exe"),
        [0xff, 0xfe, 0],
    )?;
    let complete = validate(temp.path(), true)?;
    assert!(complete.is_valid(), "{complete}");
    Ok(())
}

#[test]
fn unmeasured_pin_is_reported_and_still_valid() -> Result<(), Box<dyn std::error::Error>> {
    // Given the contract fixture with its pinned model.
    let temp = fixture()?;
    // When source validation runs.
    let report = validate(temp.path(), false)?;
    // Then validation passes while reporting that the model is outside the measured lineup.
    assert!(report.is_valid(), "{report}");
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("outside the measured lineup")),
        "expected unmeasured-lineup warning, got: {:?}",
        report.warnings
    );
    Ok(())
}

/// An agent file of the real plugin tree, read for the rule line it carries.
fn real_agent(name: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("plugin/agents/{name}.md")),
    )?)
}

/// The rule line of a class, read from a real agent of that class.
fn rule_of(name: &str) -> Result<String, Box<dyn std::error::Error>> {
    let text = real_agent(name)?;
    let line = text
        .lines()
        .find(|line| line.starts_with("- **Security tools:**"))
        .ok_or("the rule line of a class")?;
    Ok(format!("{line}\n"))
}

/// An agent file: the fixture's frontmatter under another name, tool lines and body.
fn agent_file(name: &str, tools: &str, body: &str) -> String {
    format!(
        "---\nname: {name}\ndescription: Build\nmodel: account:test/GLM-5.4\nthoughtLevel: max\n{tools}maxTurns: 40\n---\n{body}"
    )
}

#[test]
fn an_agent_declares_an_explicit_tool_list() -> Result<(), Box<dyn std::error::Error>> {
    // Given the three frontmatters the host reads as "inherit the parent's tools".
    for tools in ["", "tools:\n", "tools: \"*\"\n"] {
        let temp = fixture()?;
        write(temp.path(), AGENT, &agent_file("explorer", tools, "Body\n"))?;
        // When the agent is validated.
        let report = validate(temp.path(), false)?;
        // Then it fails, and one message says why.
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("tools must be an explicit, non-empty list")),
            "{tools:?}: {report}"
        );
    }
    Ok(())
}

#[test]
fn an_agent_with_a_shell_carries_the_rule_of_its_class_exactly_once()
-> Result<(), Box<dyn std::error::Error>> {
    // Given the rule lines of the two classes, read from the real agents.
    let prohibition = rule_of("builder")?;
    let security_run = rule_of("finding-verifier")?;
    let twice = format!("{prohibition}{prohibition}");
    let cases: [(&str, &str, &str, bool); 5] = [
        ("builder", BUILDER, "Body\n", false),
        ("explorer", EXPLORER, "Body\n", true),
        ("builder", BUILDER, &prohibition, true),
        ("builder", BUILDER, &twice, false),
        ("builder", BUILDER, &security_run, false),
    ];
    for (name, tools, body, valid) in cases {
        let temp = fixture()?;
        write(
            temp.path(),
            &format!("agents/{name}.md"),
            &agent_file(name, tools, body),
        )?;
        // When the agent is validated.
        let report = validate(temp.path(), false)?;
        // Then a shell without its class's line, or with it twice, or with the other class's, fails;
        // an agent without a shell carries no rule.
        assert_eq!(report.is_valid(), valid, "{report}");
    }
    Ok(())
}

#[test]
fn the_security_run_sentence_belongs_to_the_agent_the_table_names()
-> Result<(), Box<dyn std::error::Error>> {
    // Given the rule lines of the two classes, read from the real agents.
    let prohibition = rule_of("builder")?;
    let security_run = rule_of("finding-verifier")?;
    for (name, tools, rule, valid) in [
        ("finding-verifier", FINDING_VERIFIER, &security_run, true),
        ("finding-verifier", FINDING_VERIFIER, &prohibition, false),
        ("verifier", BUILDER, &prohibition, true),
        ("verifier", BUILDER, &security_run, false),
    ] {
        let temp = fixture()?;
        write(
            temp.path(),
            &format!("agents/{name}.md"),
            &agent_file(name, tools, rule),
        )?;
        // When the tree is validated.
        let report = validate(temp.path(), false)?;
        // Then the table alone decides the class.
        assert_eq!(report.is_valid(), valid, "{name}: {report}");
    }
    Ok(())
}

#[test]
fn a_command_that_declares_its_own_skill_holds_no_protocol()
-> Result<(), Box<dyn std::error::Error>> {
    const COMMAND: &str = "commands/ohmy-plan.md";
    const TWIN: &str = "---\ndescription: Plan\nskills: ohmy-plan\n---\n\nFollow the skill `ohmy-plan` with this request: $ARGUMENTS\n";
    let holds_no_protocol = |report: &oh_my_zcode::validator::ValidationReport| {
        report
            .errors
            .iter()
            .any(|error| error.contains("holds no protocol"))
    };
    // Given the twin command and its skill: valid (the fixture asserts it).
    // When the delegation line gains a second line, or loses one byte of itself.
    for body in [
        "Follow the skill `ohmy-plan` with this request: $ARGUMENTS\nA protocol grows here.\n",
        "Follow the skill `ohmy-plan` with this request.\n",
    ] {
        let temp = fixture()?;
        let frontmatter = TWIN.split("\n\n").next().ok_or("frontmatter")?;
        write(temp.path(), COMMAND, &format!("{frontmatter}\n\n{body}"))?;
        let report = validate(temp.path(), false)?;
        // Then the tree fails.
        assert!(holds_no_protocol(&report), "{report}");
    }
    // When the command no longer declares the skill, it is no twin: its body is free.
    let temp = fixture()?;
    write(
        temp.path(),
        COMMAND,
        "---\ndescription: Plan\n---\nA protocol of its own.\n",
    )?;
    assert!(validate(temp.path(), false)?.is_valid());
    // When the declared skill is missing, the tree fails.
    let temp = fixture()?;
    fs::remove_dir_all(temp.path().join("skills/ohmy-plan"))?;
    let report = validate(temp.path(), false)?;
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("is missing")),
        "{report}"
    );
    Ok(())
}

#[test]
fn a_document_that_uses_session8_carries_its_definition() -> Result<(), Box<dyn std::error::Error>>
{
    // Given a document of the plugin that uses the placeholder without its one definition.
    let temp = fixture()?;
    write(
        temp.path(),
        "docs/note.md",
        "Under <session8>/ the run keeps its files.\n",
    )?;
    let report = validate(temp.path(), false)?;
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("uses <session8> without carrying its one definition")),
        "{report}"
    );
    // When it carries the sentence the real documents carry, read from a real agent command.
    let command = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("plugin/commands/ohmy-security.md"),
    )?;
    let definition = command
        .lines()
        .find(|line| line.contains("<session8> is the eight characters after"))
        .ok_or("the definition in a real document")?;
    let sentence = definition
        .split(". ")
        .find(|part| part.starts_with("<session8> is"))
        .ok_or("the sentence")?;
    write(
        temp.path(),
        "docs/note.md",
        &format!("Under <session8>/ the run keeps its files. {sentence}.\n"),
    )?;
    // Then the tree is valid again.
    assert!(validate(temp.path(), false)?.is_valid());
    Ok(())
}

/// The fixture with one agent written under its name, validated as a source tree.
fn validate_agent(
    name: &str,
    tools: &str,
) -> Result<oh_my_zcode::validator::ValidationReport, Box<dyn std::error::Error>> {
    let temp = fixture()?;
    write(
        temp.path(),
        &format!("agents/{name}.md"),
        &agent_file(name, tools, "Body\n"),
    )?;
    Ok(validate(temp.path(), false)?)
}

#[test]
fn an_agent_holds_exactly_the_tools_of_its_row_in_the_rights_table()
-> Result<(), Box<dyn std::error::Error>> {
    // Given the fixture's explorer, whose row is Read, Grep, Glob, TodoWrite without Write, Edit.
    let builder_denied = format!("{BUILDER}disallowedTools: Write\n");
    let cases: [(&str, &str, &[&str]); 6] = [
        // the row in another order: valid
        (
            "explorer",
            "tools: TodoWrite, Glob, Grep, Read\ndisallowedTools: Edit, Write\n",
            &[],
        ),
        // a shell the row does not grant
        (
            "explorer",
            "tools: Read, Grep, Glob, Bash, TodoWrite\ndisallowedTools: Write, Edit\n",
            &["explorer", "tools", "Bash"],
        ),
        // a tool of the row missing
        (
            "explorer",
            "tools: Read, Grep, TodoWrite\ndisallowedTools: Write, Edit\n",
            &["explorer", "tools", "Glob"],
        ),
        // the denial dropped
        (
            "explorer",
            "tools: Read, Grep, Glob, TodoWrite\n",
            &["explorer", "disallowedTools", "Write"],
        ),
        // a denial the row does not carry
        (
            "builder",
            &builder_denied,
            &["builder", "disallowedTools", "Write"],
        ),
        // an agent without a row
        ("ohmy-builder", EXPLORER, &["ohmy-builder", "no row"]),
    ];
    for (name, tools, expected) in cases {
        // When the tree holding the agent is validated.
        let report = validate_agent(name, tools)?;
        // Then a frontmatter that leaves its row, or an agent with no row, fails with a message that
        // names the agent and the difference; the row in any order is valid.
        if expected.is_empty() {
            assert!(report.is_valid(), "{name}: {report}");
        } else {
            assert!(
                report
                    .errors
                    .iter()
                    .any(|error| error.contains("rights table")
                        && expected.iter().all(|part| error.contains(part))),
                "{name} {tools:?}: {report}"
            );
        }
    }
    Ok(())
}
