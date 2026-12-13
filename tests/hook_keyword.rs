//! The keyword hook (`UserPromptSubmit`): a prompt that opens with `!plan` or `!swarm` loads the
//! twin skill; the hook refuses nothing and answers with one instruction.

use oh_my_zcode::hook;
use serde_json::{Value, json};
use std::fs;

const SESSION: &str = "sess_54a9c0de-7a11-4c0f-9e2b-6f1d3c8b5a70";

/// Runs the handler in-process on a payload: the parsed stdout, `None` for no byte.
fn keyword(payload: &Value) -> Result<Option<Value>, Box<dyn std::error::Error>> {
    let output = hook::run("keyword", &serde_json::to_vec(payload)?)?;
    Ok(output.map(|text| serde_json::from_str(&text)).transpose()?)
}

/// The context the hook injects, and whether any `decision` stands in the output.
fn context(output: Option<&Value>) -> (String, bool) {
    let text = output
        .and_then(|value| value.pointer("/hookSpecificOutput/additionalContext"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let decides = output.is_some_and(|value| {
        value.get("decision").is_some() || value.pointer("/hookSpecificOutput/decision").is_some()
    });
    (text.to_owned(), decides)
}

#[test]
fn a_keyword_at_the_start_of_the_prompt_loads_its_skill() -> Result<(), Box<dyn std::error::Error>>
{
    // Given prompts that open with a keyword, in any case, after blanks, alone or with a request.
    let root = tempfile::tempdir()?;
    for (prompt, skill) in [
        ("!plan build a login page", "ohmy-plan"),
        ("!swarm fix the orders API", "ohmy-swarm"),
        ("  !PLAN build a login page", "ohmy-plan"),
        ("!Swarm fix the orders API", "ohmy-swarm"),
        ("!plan", "ohmy-plan"),
        ("\n!swarm", "ohmy-swarm"),
        ("!plan\n\nthe whole request follows", "ohmy-plan"),
    ] {
        // When the hook reads the prompt.
        let payload = json!({"session_id": SESSION, "cwd": root.path(), "prompt": prompt});
        let output = keyword(&payload)?;
        // Then it names the twin skill, in a context, and decides nothing.
        let (text, decides) = context(output.as_ref());
        assert!(
            text.contains(&format!("Skill tool for `{skill}`")),
            "{prompt:?}: {text}"
        );
        assert!(text.contains("the request is the text of the message after the keyword"));
        assert_eq!(
            output
                .as_ref()
                .and_then(|value| value.pointer("/hookSpecificOutput/hookEventName")),
            Some(&json!("UserPromptSubmit")),
            "{prompt:?}"
        );
        assert!(!decides, "{prompt:?}: {output:?}");
    }
    Ok(())
}

#[test]
fn anything_else_is_empty_output() -> Result<(), Box<dyn std::error::Error>> {
    // Given prompts that carry the word in a position or a form that is not the keyword.
    let root = tempfile::tempdir()?;
    for prompt in [
        "!planning",
        "please !plan this",
        "`!plan build a login page`",
        "```\n!plan build a login page\n```",
        "! plan build a login page",
        "!plan!swarm build a login page",
        "build a login page",
        "!",
    ] {
        // When the hook reads the prompt.
        let payload = json!({"session_id": SESSION, "cwd": root.path(), "prompt": prompt});
        let output = keyword(&payload)?;
        // Then no byte leaves the hook.
        assert!(output.is_none(), "{prompt:?}: {output:?}");
    }
    Ok(())
}

#[test]
fn a_frame_the_hook_can_read_never_fails() -> Result<(), Box<dyn std::error::Error>> {
    // Given well-formed frames whose prompt, id or directory is absent or of another type.
    let root = tempfile::tempdir()?;
    for payload in [
        json!({"session_id": SESSION, "cwd": root.path()}),
        json!({"session_id": SESSION, "cwd": root.path(), "prompt": 123}),
        json!({"session_id": SESSION, "cwd": root.path(), "prompt": null}),
        json!({"prompt": "a message without a keyword"}),
        json!({}),
        json!({"session_id": 123, "cwd": 5, "prompt": "!plan build a login page"}),
    ] {
        // When the hook reads the frame.
        let output = hook::run("keyword", &serde_json::to_vec(&payload)?)?;
        // Then it answers: empty without a keyword, the instruction with one — never an error.
        let expected =
            payload.get("prompt").and_then(Value::as_str) == Some("!plan build a login page");
        assert_eq!(output.is_some(), expected, "{payload}");
    }
    // A frame that is not JSON is the main's generic path, as for every hook.
    assert!(hook::run("keyword", b"{broken").is_err());
    Ok(())
}

#[test]
fn a_detected_keyword_is_journalled() -> Result<(), Box<dyn std::error::Error>> {
    // Given a session with an id and a detected keyword.
    let root = tempfile::tempdir()?;
    let payload = json!({"session_id": SESSION, "cwd": root.path(), "prompt": "!swarm fix it"});
    assert!(keyword(&payload)?.is_some());
    // When the evidence journal is read.
    let journal = fs::read_to_string(
        root.path()
            .join(".oh-my-zcode/evidence")
            .join(format!("{SESSION}.jsonl")),
    )?;
    // Then one line records the keyword, and nothing else of this hook is written.
    let lines: Vec<&str> = journal.lines().collect();
    assert_eq!(lines.len(), 1, "{journal}");
    let line = lines.first().expect("one line");
    assert!(line.contains(r#""kind":"keyword""#), "{journal}");
    assert!(line.contains(r#""keyword":"swarm""#), "{journal}");
    Ok(())
}
