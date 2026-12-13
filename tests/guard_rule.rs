use oh_my_zcode::guard::{
    self, ARMED_REFUSAL_LINE2, Decision, GuardState, STATE_FILE, contains_dir, evaluate,
    format_armed_refusal, format_no_grammar_refusal, format_unarmed_refusal, guarded_names,
    prepend_dir, remove_dir, session_notice_for,
};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs;
use std::path::Path;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Stand-in for the shim: plain bytes, never an executable, so no antivirus has anything to flag.
const FAKE_SHIM: &[u8] = b"oh-my-zcode test payload: not an executable";

fn current_marker(shim: &[u8]) -> GuardState {
    GuardState {
        schema: "oh-my-zcode/guard-state/v1".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        plugin_id: "oh-my-zcode@unknoownu".to_owned(),
        shim_sha256: hex::encode(Sha256::digest(shim)),
        names: guarded_names().iter().map(|s| (*s).to_owned()).collect(),
    }
}

/// Write a current marker and one fake `<name>.exe` per guarded name; returns the user `PATH`
/// holding the guard directory.
fn write_fake_guard(guard_dir: &Path) -> Result<String, Box<dyn std::error::Error>> {
    fs::create_dir_all(guard_dir)?;
    for name in guarded_names() {
        fs::write(guard_dir.join(format!("{name}.exe")), FAKE_SHIM)?;
    }
    let marker = current_marker(FAKE_SHIM);
    fs::write(guard_dir.join(STATE_FILE), serde_json::to_vec(&marker)?)?;
    Ok(prepend_dir(Some(r"C:\Tools;"), guard_dir))
}

fn os(items: &[&str]) -> Vec<OsString> {
    items.iter().map(OsString::from).collect()
}

fn write_scope(root: &Path, expires_at: &str) -> std::io::Result<()> {
    let dir = root.join(".oh-my-zcode").join("security");
    fs::create_dir_all(&dir)?;
    fs::write(
        dir.join("active_scope.json"),
        serde_json::json!({
            "targets": ["x.example.com"],
            "env": "dev",
            "granted_at": "2020-01-01T00:00:00Z",
            "expires_at": expires_at,
            "source": "invocation",
        })
        .to_string(),
    )
}

#[test]
fn guarded_names_has_twelve_entries_matching_scope_gate() {
    let names = guarded_names();
    assert_eq!(names.len(), 12);
    assert!(names.contains(&"nuclei"));
    assert!(names.contains(&"semgrep"));
    assert!(names.contains(&"zap.sh"));
}

#[test]
fn h3_unarmed_and_own_server_exception() -> TestResult {
    let tmp = tempfile::tempdir()?;
    assert!(matches!(
        evaluate("semgrep", &os(&["mcp"]), tmp.path(), true),
        Decision::Allow { own_server: true }
    ));
    match evaluate(
        "nuclei",
        &os(&["-u", "https://x.example.com"]),
        tmp.path(),
        true,
    ) {
        Decision::RefuseUnarmed { tool, .. } => assert_eq!(
            format_unarmed_refusal(&tool),
            "nuclei is guarded by oh-my-zcode: it runs only inside an armed security scope. Arm it by running /ohmy-redteam <target> in a ZCode session for this project; the scope lasts 60 minutes. Do not go around this guard by a path or a changed PATH."
        ),
        other => panic!("expected RefuseUnarmed, got {other:?}"),
    }
    write_scope(tmp.path(), "2021-01-01T00:00:00Z")?;
    assert!(matches!(
        evaluate(
            "nuclei",
            &os(&["-u", "https://x.example.com"]),
            tmp.path(),
            false
        ),
        Decision::RefuseUnarmed { .. }
    ));
    Ok(())
}

#[test]
fn h3_armed_grammar_precedes_stdin() -> TestResult {
    let tmp = tempfile::tempdir()?;
    write_scope(tmp.path(), "2099-01-01T00:00:00Z")?;

    match evaluate(
        "nuclei",
        &os(&["-u", "https://evil.example"]),
        tmp.path(),
        true,
    ) {
        Decision::RefuseArmed { reason, .. } => assert_eq!(
            format_armed_refusal(&reason),
            format!(
                "Scope gate: host not in scope targets: https://evil.example\n{ARMED_REFUSAL_LINE2}"
            )
        ),
        other => panic!("expected target refusal before stdin refusal, got {other:?}"),
    }
    match evaluate(
        "nuclei",
        &os(&["-u", "https://x.example.com"]),
        tmp.path(),
        true,
    ) {
        Decision::RefuseArmed { reason, .. } => assert_eq!(
            format_armed_refusal(&reason),
            format!(
                "Scope gate: unsupported target syntax: attack commands require one invocation without pipes, redirections or substitutions\n{ARMED_REFUSAL_LINE2}"
            )
        ),
        other => panic!("expected stdin refusal, got {other:?}"),
    }
    Ok(())
}

#[test]
fn h3_armed_allows_valid_targets_and_refuses_grammarless_tools() -> TestResult {
    let tmp = tempfile::tempdir()?;
    write_scope(tmp.path(), "2099-01-01T00:00:00Z")?;

    assert!(matches!(
        evaluate(
            "nuclei",
            &os(&["-u", "https://x.example.com", "-silent"]),
            tmp.path(),
            false
        ),
        Decision::Allow { own_server: false }
    ));
    assert!(matches!(
        evaluate(
            "zap.sh.exe",
            &os(&["-quickurl", "https://x.example.com"]),
            tmp.path(),
            false
        ),
        Decision::Allow { own_server: false }
    ));
    Ok(())
}

#[test]
fn grammarless_tools_have_their_own_refusal_armed_or_not() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let cases = [
        ("semgrep", &["scan"][..]),
        ("semgrep", &["--version"][..]),
        ("hydra", &["-l", "a"][..]),
    ];
    for armed in [false, true] {
        if armed {
            write_scope(tmp.path(), "2099-01-01T00:00:00Z")?;
        }
        for (tool, args) in cases {
            match evaluate(tool, &os(args), tmp.path(), false) {
                Decision::RefuseNoGrammar { tool: refused } => assert_eq!(
                    format_no_grammar_refusal(&refused),
                    format!(
                        "{tool} is guarded by oh-my-zcode: the scope gate has no target grammar for it, so it does not run while the guard is installed, armed or not. Do not go around this guard by a path or a changed PATH."
                    )
                ),
                other => panic!("{tool} armed={armed}: expected RefuseNoGrammar, got {other:?}"),
            }
        }
    }
    assert!(matches!(
        evaluate("semgrep", &os(&["mcp"]), tmp.path(), true),
        Decision::Allow { own_server: true }
    ));
    Ok(())
}

#[test]
fn session_notice_checks_dir_marker_and_path_entry() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let guard_dir = tmp.path().join("guard");
    let exe = tmp.path().join("oh-my-zcode.exe");
    let with_guard = prepend_dir(Some(r"C:\Tools;"), &guard_dir);

    let notice = session_notice_for(&guard_dir, &exe, Some(&with_guard)).expect("missing dir");
    assert!(notice.starts_with("GUARD oh-my-zcode:"));
    assert!(notice.contains("guard install --apply"));

    fs::create_dir_all(&guard_dir)?;
    assert!(session_notice_for(&guard_dir, &exe, Some(&with_guard)).is_some());

    let mut marker = current_marker(FAKE_SHIM);
    marker.version = "0.0.1".to_owned();
    fs::write(guard_dir.join(STATE_FILE), serde_json::to_vec(&marker)?)?;
    assert!(session_notice_for(&guard_dir, &exe, Some(&with_guard)).is_some());

    write_fake_guard(&guard_dir)?;
    assert!(session_notice_for(&guard_dir, &exe, Some(r"C:\Tools;")).is_some());
    assert_eq!(
        session_notice_for(&guard_dir, &exe, Some(&with_guard)),
        None
    );

    let (after_remove, changed) = remove_dir(&with_guard, &guard_dir);
    assert!(changed);
    assert_eq!(contains_dir(&after_remove, &guard_dir), None);
    assert!(session_notice_for(&guard_dir, &exe, Some(&after_remove)).is_some());
    Ok(())
}

#[test]
fn session_notice_names_a_missing_shim() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let guard_dir = tmp.path().join("guard");
    let exe = tmp.path().join("oh-my-zcode.exe");
    let with_guard = write_fake_guard(&guard_dir)?;
    fs::remove_file(guard_dir.join("nuclei.exe"))?;

    let notice = session_notice_for(&guard_dir, &exe, Some(&with_guard)).ok_or("no notice")?;
    assert_eq!(
        notice,
        format!(
            "GUARD oh-my-zcode: Windows execution guard shims missing or altered: nuclei.exe missing. An antivirus may have removed or changed them. Bare-name launches of nuclei are not intercepted until the guard is reinstalled with `\"{}\" guard install --apply`, then fully quit and relaunch ZCode.",
            exe.display()
        )
    );
    Ok(())
}

#[test]
fn session_notice_names_an_altered_shim() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let guard_dir = tmp.path().join("guard");
    let exe = tmp.path().join("oh-my-zcode.exe");
    let with_guard = write_fake_guard(&guard_dir)?;
    fs::write(guard_dir.join("semgrep.exe"), b"changed payload")?;

    let notice = session_notice_for(&guard_dir, &exe, Some(&with_guard)).ok_or("no notice")?;
    assert!(
        notice.contains(": semgrep.exe altered. An antivirus may"),
        "{notice}"
    );
    assert!(
        notice.contains("launches of semgrep are not intercepted"),
        "{notice}"
    );

    fs::remove_file(guard_dir.join("nuclei.exe"))?;
    let notice = session_notice_for(&guard_dir, &exe, Some(&with_guard)).ok_or("no notice")?;
    assert!(
        notice.contains(": nuclei.exe missing, semgrep.exe altered. "),
        "{notice}"
    );
    assert!(
        notice.contains("launches of nuclei, semgrep are not"),
        "{notice}"
    );
    assert!(!notice.contains("sqlmap"), "{notice}");
    Ok(())
}

#[test]
fn guard_list_prints_all_twelve_names() -> TestResult {
    let mut buf = Vec::new();
    guard::run_list(&mut buf)?;
    let text = String::from_utf8(buf)?;
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines, guarded_names());
    Ok(())
}

#[test]
fn unexpected_files_flags_stray_sh_file_in_guard_dir() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let names: Vec<String> = guarded_names().iter().map(|s| (*s).to_owned()).collect();
    let expected = guard::expected_guard_files(&names);
    for name in &names {
        fs::write(tmp.path().join(format!("{name}.exe")), b"shim")?;
    }
    fs::write(tmp.path().join(STATE_FILE), b"{}")?;
    assert!(guard::unexpected_files(tmp.path(), &expected)?.is_empty());

    fs::write(tmp.path().join("zap.sh"), b"#!/bin/sh\n")?;
    assert_eq!(
        guard::unexpected_files(tmp.path(), &expected)?,
        vec!["zap.sh".to_owned()]
    );
    Ok(())
}
