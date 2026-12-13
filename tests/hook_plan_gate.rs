//! The plan gate (`PreToolUse` for `Write|Edit`), row by row: the case table of the plan (section
//! 6.6 of its scaffold), through the built binary, on temporary roots.

use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tempfile::TempDir;

const SESSION: &str = "sess_54a9c0de-7a11-4c0f-9e2b-6f1d3c8b5a70";
const FOLDER: &str = "20261129-0000_gate-test_54a9c0de";
const SECOND: &str = "20261129-0001_second_54a9c0de";
const DRAFT: &str = "a title\n\n**Status**: DRAFT\n";
const READY: &str = "**Status**: PLAN READY\nthe plan\n";
const EXITS: &str = "Two ways out: bring the plan to PLAN READY by continuing the plan protocol; or, if the user abandoned the plan, the user deletes or renames the plan folder — never you.";
const OPEN: &str = "Plan gate: a plan of this session is not PLAN READY, so no file outside .oh-my-zcode may be written.";
#[cfg(windows)]
const DOT_OR_SPACE: &str = "Plan gate: a component of the path ends in a dot or a space: Windows resolves it to another name and the gate cannot say where the write lands; write the name without it.";
#[cfg(windows)]
const NOT_LOCATABLE: &str = "Plan gate: the gate cannot locate this path with certainty";
const EMPTY: &str = "Plan gate: the path is empty: the gate cannot say where the write lands.";
const NO_PATH: &str =
    "Plan gate: this tool call carries no file path, so the gate cannot read where the write lands";

#[derive(Debug, Deserialize)]
struct Block {
    decision: String,
    reason: String,
}

/// A root that holds `.oh-my-zcode\`, so it is its own read root.
fn state_root() -> Result<TempDir, Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    fs::create_dir_all(root.path().join(".oh-my-zcode"))?;
    Ok(root)
}

/// A plan folder of the session, holding the given `plan.md` (`None`: no plan file).
fn plan(
    root: &Path,
    name: &str,
    plan_md: Option<&str>,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let folder = root.join(".oh-my-zcode/plans").join(name);
    fs::create_dir_all(&folder)?;
    if let Some(text) = plan_md {
        fs::write(folder.join("plan.md"), text)?;
    }
    Ok(folder)
}

/// A path as the gate writes it in a reason: canonical, without the verbatim prefix.
fn shown(path: &Path) -> String {
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = canonical.to_string_lossy();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
}

/// An absolute path under an existing directory, in the same spelling, its components joined by
/// the platform's separator.
fn abs(directory: &Path, parts: &[&str]) -> String {
    let mut path = PathBuf::from(shown(directory));
    for part in parts {
        path.push(part);
    }
    path.to_string_lossy().into_owned()
}

/// A relative path, its components joined by the platform's separator.
fn rel(parts: &[&str]) -> String {
    parts
        .iter()
        .collect::<PathBuf>()
        .to_string_lossy()
        .into_owned()
}

/// The hook's stdin for a tool call: the camelCase input and the aliases the host adds.
fn stdin(session: &str, root: &Path, tool: &str, tool_input: &Value) -> Value {
    json!({
        "cwd": root, "hookEventName": "PreToolUse", "mode": "default", "riskLevel": "medium",
        "sessionId": session, "session_id": session, "timestamp": "2026-11-29T00:00:00.000Z",
        "toolCallId": "call-1", "toolUseId": "call-1", "tool_use_id": "call-1",
        "toolName": tool, "tool_name": tool, "toolInput": tool_input, "tool_input": tool_input,
    })
}

/// The stdin of a `Write` call.
fn write(root: &Path, file_path: &str) -> Value {
    stdin(
        SESSION,
        root,
        "Write",
        &json!({"file_path": file_path, "content": "x"}),
    )
}

/// The same stdin under another session id.
fn of_session(payload: &Value, session: &Value) -> Result<Value, Box<dyn std::error::Error>> {
    let mut payload = payload.clone();
    payload
        .as_object_mut()
        .ok_or("a JSON object")?
        .insert("session_id".to_owned(), session.clone());
    Ok(payload)
}

/// Runs `hook plan_gate` in `root` — the child's directory is `root`, as the host starts it — and
/// returns the block on stdout, `None` for no byte.
fn gate(root: &Path, payload: &Value) -> Result<Option<Block>, Box<dyn std::error::Error>> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_oh-my-zcode"))
        .args(["hook", "plan_gate"])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("stdin unavailable")?
        .write_all(&serde_json::to_vec(payload)?)?;
    let output = child.wait_with_output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    if output.stdout.is_empty() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_slice(&output.stdout)?))
}

/// The reason of the block the gate answers.
fn blocked(root: &Path, payload: &Value) -> Result<String, Box<dyn std::error::Error>> {
    let block = gate(root, payload)?.ok_or("a block on stdout")?;
    assert_eq!(block.decision, "block");
    Ok(block.reason)
}

fn allows(root: &Path, payload: &Value) -> Result<(), Box<dyn std::error::Error>> {
    assert!(
        gate(root, payload)?.is_none(),
        "{}",
        serde_json::to_string(payload)?
    );
    Ok(())
}

/// The evidence journal of the session, under the root it journalled in.
fn journal(root: &Path) -> Result<String, Box<dyn std::error::Error>> {
    Ok(fs::read_to_string(
        root.join(".oh-my-zcode/evidence")
            .join(format!("{SESSION}.jsonl")),
    )?)
}

#[test]
fn a_draft_plan_blocks_a_write_outside_the_state_tree() -> Result<(), Box<dyn std::error::Error>> {
    // Given a session whose plan folder holds a draft.
    let root = state_root()?;
    let outside = root.path().join("src/main.rs");
    fs::create_dir_all(outside.parent().expect("src"))?;
    fs::write(&outside, "fn main() {}")?;
    let folder = plan(root.path(), FOLDER, Some(DRAFT))?;
    // When a write outside .oh-my-zcode is announced.
    let reason = blocked(root.path(), &write(root.path(), &shown(&outside)))?;
    // Then the block names the clause, the two exits, the target, the exempt tree and the open folder.
    assert!(reason.starts_with(OPEN), "{reason}");
    assert!(
        reason.contains(&format!(
            "This write would land on {}, outside {}. ",
            shown(&outside),
            shown(&root.path().join(".oh-my-zcode"))
        )),
        "{reason}"
    );
    assert!(reason.contains(EXITS), "{reason}");
    assert!(
        reason.ends_with(&format!("Open plan: {}.", shown(&folder))),
        "{reason}"
    );
    assert!(!reason.contains(r"\\?\"), "{reason}");
    // The clause and the exits fit what the host keeps of a tool error: 500 UTF-16 code units.
    let end = reason.find(EXITS).expect("the exits") + EXITS.len();
    let head = reason.get(..end).expect("the head of the reason");
    assert!(
        head.encode_utf16().count() <= 500,
        "{}",
        head.encode_utf16().count()
    );
    // And the journal records the block.
    assert!(journal(root.path())?.contains(r#""kind":"plan_block""#));
    Ok(())
}

#[test]
fn a_ready_plan_a_folder_without_one_and_no_folder_leave_the_write_alone()
-> Result<(), Box<dyn std::error::Error>> {
    // Given the ways a session holds nothing open.
    let root = state_root()?;
    let outside = abs(root.path(), &["src", "main.rs"]);
    // No folder of the session at all.
    allows(root.path(), &write(root.path(), &outside))?;
    // A folder of the session without a plan.md.
    plan(root.path(), FOLDER, None)?;
    allows(root.path(), &write(root.path(), &outside))?;
    // A folder of another session holding a draft.
    plan(root.path(), "20261129-0002_other_aaa2cedc", Some(DRAFT))?;
    allows(root.path(), &write(root.path(), &outside))?;
    // A plan.md marked PLAN READY on its first line.
    plan(root.path(), FOLDER, Some(READY))?;
    allows(root.path(), &write(root.path(), &outside))?;
    // Then nothing was journalled: the gate was never armed.
    assert!(!root.path().join(".oh-my-zcode/evidence").exists());
    Ok(())
}

#[test]
fn a_file_that_does_not_exist_yet_is_judged_by_where_it_lands()
-> Result<(), Box<dyn std::error::Error>> {
    // Given a draft plan.
    let root = state_root()?;
    let folder = plan(root.path(), FOLDER, Some(DRAFT))?;
    // When the target lacks several components, outside.
    let reason = blocked(
        root.path(),
        &write(root.path(), &abs(root.path(), &["docs", "a", "b", "c.md"])),
    )?;
    // Then the block is the gate's own, never the generic I/O failure.
    assert!(reason.starts_with(OPEN), "{reason}");
    assert!(!reason.contains("Hook I/O failed"), "{reason}");
    // When the dots run through a missing directory, with and without the verbatim prefix.
    let dotted = abs(
        root.path(),
        &[".oh-my-zcode", "missing", "..", "..", "src", "main.rs"],
    );
    let mut targets = vec![dotted.clone()];
    if cfg!(windows) {
        targets.push(format!(r"\\?\{dotted}"));
    }
    for target in targets {
        let reason = blocked(root.path(), &write(root.path(), &target))?;
        assert!(reason.starts_with(OPEN), "{target}: {reason}");
    }
    // When the new file stands inside the plan folder.
    allows(
        root.path(),
        &write(root.path(), &abs(&folder, &["notes.md"])),
    )?;
    Ok(())
}

#[test]
fn a_relative_path_is_the_same_path() -> Result<(), Box<dyn std::error::Error>> {
    // Given a draft plan.
    let root = state_root()?;
    fs::create_dir_all(root.path().join("src"))?;
    let folder = plan(root.path(), FOLDER, Some(DRAFT))?;
    let absolute = blocked(
        root.path(),
        &write(root.path(), &abs(root.path(), &["src", "main.rs"])),
    )?;
    // When the same file is named relative to the working directory.
    let relative = blocked(root.path(), &write(root.path(), &rel(&["src", "main.rs"])))?;
    // Then the two refusals are one.
    assert_eq!(absolute, relative);
    // A relative path that escapes upward is a write outside, blocked like any other, and the
    // block names where the host would land it: one directory above the root.
    let reason = blocked(
        root.path(),
        &write(root.path(), &rel(&["..", "elsewhere", "x.md"])),
    )?;
    assert!(reason.starts_with(OPEN), "{reason}");
    let above = root.path().parent().expect("the parent of the root");
    assert!(
        reason.contains(&format!(
            "This write would land on {}, ",
            abs(above, &["elsewhere", "x.md"])
        )),
        "{reason}"
    );
    // A relative path inside the plan folder is allowed.
    allows(
        root.path(),
        &write(
            root.path(),
            &rel(&[".oh-my-zcode", "plans", FOLDER, "notes.md"]),
        ),
    )?;
    // With a READY plan the relative path is allowed like the absolute one.
    fs::write(folder.join("plan.md"), READY)?;
    allows(root.path(), &write(root.path(), &rel(&["src", "main.rs"])))?;
    Ok(())
}

#[test]
fn the_whole_state_tree_is_exempt() -> Result<(), Box<dyn std::error::Error>> {
    // Given a draft plan.
    let root = state_root()?;
    plan(root.path(), FOLDER, Some(DRAFT))?;
    // When the write lands under .oh-my-zcode, outside the plan folder.
    allows(
        root.path(),
        &write(
            root.path(),
            &abs(root.path(), &[".oh-my-zcode", "research", "notes.md"]),
        ),
    )?;
    // Then it is allowed, and journalled as a pass of the armed gate.
    assert!(journal(root.path())?.contains(r#""kind":"plan_pass""#));
    Ok(())
}

#[test]
fn several_folders_of_one_session() -> Result<(), Box<dyn std::error::Error>> {
    // Given two plan folders of the session, both drafts.
    let root = state_root()?;
    let first = plan(root.path(), FOLDER, Some(DRAFT))?;
    let second = plan(root.path(), SECOND, Some(DRAFT))?;
    let outside = abs(root.path(), &["src", "main.rs"]);
    // When a write outside is announced.
    let reason = blocked(root.path(), &write(root.path(), &outside))?;
    // Then the block names both folders, in name order.
    assert!(
        reason.ends_with(&format!(
            "Open plan: {}; {}.",
            shown(&first),
            shown(&second)
        )),
        "{reason}"
    );
    // A write inside either folder is allowed.
    for folder in [&first, &second] {
        allows(
            root.path(),
            &write(root.path(), &abs(folder, &["notes.md"])),
        )?;
    }
    // When one plan becomes READY.
    fs::write(second.join("plan.md"), READY)?;
    // Then only the draft folder is named, and the READY folder still takes its own writes.
    let reason = blocked(root.path(), &write(root.path(), &outside))?;
    assert!(reason.contains(&shown(&first)), "{reason}");
    assert!(!reason.contains(&shown(&second)), "{reason}");
    allows(
        root.path(),
        &write(root.path(), &abs(&second, &["report.md"])),
    )?;
    Ok(())
}

#[test]
fn inputs_without_a_path() -> Result<(), Box<dyn std::error::Error>> {
    // Given a draft plan.
    let root = state_root()?;
    plan(root.path(), FOLDER, Some(DRAFT))?;
    let patch = json!({ "patch_text": "*** Begin Patch" });
    // When a matched call carries no file_path (an ApplyPatch call).
    let reason = blocked(
        root.path(),
        &stdin(SESSION, root.path(), "ApplyPatch", &patch),
    )?;
    // Then the block says the gate could not read the path.
    assert!(reason.starts_with(NO_PATH), "{reason}");
    assert!(reason.contains(EXITS), "{reason}");
    // When the path is empty.
    let reason = blocked(root.path(), &write(root.path(), ""))?;
    assert!(reason.starts_with(EMPTY), "{reason}");
    // The same file through Edit is refused like the Write.
    let outside = abs(root.path(), &["src", "main.rs"]);
    let edit = json!({"file_path": outside, "old_string": "a", "new_string": "b"});
    assert_eq!(
        blocked(root.path(), &stdin(SESSION, root.path(), "Edit", &edit))?,
        blocked(root.path(), &write(root.path(), &outside))?
    );
    // Not armed, the two inputs are empty output.
    let other = state_root()?;
    assert!(
        gate(
            other.path(),
            &stdin(SESSION, other.path(), "ApplyPatch", &patch)
        )?
        .is_none()
    );
    assert!(gate(other.path(), &write(other.path(), ""))?.is_none());
    Ok(())
}

#[test]
fn ids_without_a_suffix_never_arm() -> Result<(), Box<dyn std::error::Error>> {
    // Given a draft plan folder named for the session.
    let root = state_root()?;
    plan(root.path(), FOLDER, Some(DRAFT))?;
    let outside = abs(root.path(), &["src", "main.rs"]);
    let payload = write(root.path(), &outside);
    // When the id carries no suffix (the suites' short id).
    let short = of_session(&payload, &json!("sess-test"))?;
    assert!(gate(root.path(), &short)?.is_none());
    // When the id is a fork's: of the host's shape, with another suffix.
    let fork = of_session(
        &payload,
        &json!("sess_7f3a9c21-5b4e-4d8a-9c16-2e0b7f5a3d84"),
    )?;
    assert!(gate(root.path(), &fork)?.is_none());
    // When the id is a number: the main's generic block, whatever the disk holds.
    let numbered = of_session(&payload, &json!(123))?;
    let block = gate(root.path(), &numbered)?.expect("a block");
    assert!(
        block.reason.starts_with("Invalid hook input:"),
        "{}",
        block.reason
    );
    Ok(())
}

/// P: forms Windows resolves against a drive or a directory the gate does not read.
#[cfg(windows)]
#[test]
fn paths_the_gate_cannot_locate() -> Result<(), Box<dyn std::error::Error>> {
    // Given a draft plan.
    let root = state_root()?;
    plan(root.path(), FOLDER, Some(DRAFT))?;
    // When the path is root-relative, then drive-relative.
    for target in [
        r"\src\main.rs".to_owned(),
        r"/src/main.rs".to_owned(),
        r"C:src\main.rs".to_owned(),
    ] {
        let reason = blocked(root.path(), &write(root.path(), &target))?;
        // Then the block says the gate cannot locate it and asks for an absolute path.
        assert!(reason.starts_with(NOT_LOCATABLE), "{reason}");
        assert!(
            reason.contains("write the path as an absolute path"),
            "{reason}"
        );
        assert!(reason.contains(EXITS), "{reason}");
    }
    // Not armed, the same strings are empty output.
    let other = state_root()?;
    for target in [r"\src\main.rs", r"C:src\main.rs"] {
        allows(other.path(), &write(other.path(), target))?;
    }
    Ok(())
}

#[test]
fn the_status_line_is_read_by_one_rule() -> Result<(), Box<dyn std::error::Error>> {
    // Given a plan folder and the ways a plan.md is not READY.
    let root = state_root()?;
    let folder = plan(root.path(), FOLDER, Some(DRAFT))?;
    let outside = abs(root.path(), &["src", "main.rs"]);
    let bulleted =
        "# a title\n\n**Session**: x\n**Created**: x\n- **Status**: PLAN READY\nthe plan\n";
    let late = format!("{}**Status**: PLAN READY\n", "line\n".repeat(20));
    for text in [
        bulleted,
        late.as_str(),
        "**Status**: PLAN REVISE\n",
        "no status line at all\n",
        "**Status**: PLAN READY (a draft)\n",
    ] {
        fs::write(folder.join("plan.md"), text)?;
        // When a write outside is announced.
        let reason = blocked(root.path(), &write(root.path(), &outside))?;
        // Then the plan is not READY and the block names the folder.
        assert!(reason.starts_with(OPEN), "{text:?}: {reason}");
        assert!(reason.contains(&shown(&folder)), "{reason}");
    }
    // A plan.md that cannot be read (a directory stands there) is not READY, never an I/O failure.
    fs::remove_file(folder.join("plan.md"))?;
    fs::create_dir(folder.join("plan.md"))?;
    let reason = blocked(root.path(), &write(root.path(), &outside))?;
    assert!(reason.starts_with(OPEN), "{reason}");
    assert!(!reason.contains("Hook I/O failed"), "{reason}");
    Ok(())
}

/// V: Windows strips a trailing dot or space from a name.
#[cfg(windows)]
#[test]
fn a_component_ending_in_a_dot_or_a_space_is_refused() -> Result<(), Box<dyn std::error::Error>> {
    // Given a draft plan.
    let root = state_root()?;
    let folder = plan(root.path(), FOLDER, Some(DRAFT))?;
    // When a component ends in a dot or a space: the escape, and a file inside the tree.
    for target in [
        abs(root.path(), &[".oh-my-zcode.", "plans", "new.md"]),
        abs(&folder, &["notes.md."]),
        abs(root.path(), &["report.md "]),
    ] {
        let reason = blocked(root.path(), &write(root.path(), &target))?;
        // Then V's own reason answers, permanently.
        assert!(reason.starts_with(DOT_OR_SPACE), "{reason}");
        assert!(reason.contains(EXITS), "{reason}");
    }
    // Not armed, the same path is empty output.
    let other = state_root()?;
    allows(
        other.path(),
        &write(other.path(), &abs(&folder, &["notes.md."])),
    )?;
    Ok(())
}

/// On Unix a path names its file exactly: a trailing dot or space, a backslash or a drive letter is
/// part of a name, and a path with a root is absolute. Each is located, and judged by where it lands.
#[cfg(not(windows))]
#[test]
fn unix_paths_name_their_file_exactly() -> Result<(), Box<dyn std::error::Error>> {
    // Given a draft plan.
    let root = state_root()?;
    let folder = plan(root.path(), FOLDER, Some(DRAFT))?;
    // When a name ends in a dot inside the plan folder, the write is allowed.
    allows(
        root.path(),
        &write(root.path(), &abs(&folder, &["notes.md."])),
    )?;
    // When the names land outside, the open-plan refusal names the exact target.
    for target in [
        abs(root.path(), &[".oh-my-zcode.", "plans", "new.md"]),
        abs(root.path(), &["report.md "]),
        abs(root.path(), &[r"\src\main.rs"]),
        abs(root.path(), &[r"C:src\main.rs"]),
    ] {
        let name = target.rsplit('/').next().unwrap_or_default();
        let relative = blocked(root.path(), &write(root.path(), name))?;
        let reason = blocked(root.path(), &write(root.path(), &target))?;
        assert!(reason.starts_with(OPEN), "{target}: {reason}");
        if !target.contains(".oh-my-zcode.") {
            assert_eq!(relative, reason);
        }
        assert!(
            reason.contains(&format!("This write would land on {target}, ")),
            "{reason}"
        );
    }
    // A path with a root is absolute: located, and refused as a write outside.
    let reason = blocked(root.path(), &write(root.path(), "/src/main.rs"))?;
    assert!(reason.starts_with(OPEN), "{reason}");
    Ok(())
}
