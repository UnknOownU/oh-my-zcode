//! The keyword hook (`UserPromptSubmit`): a prompt that opens with `!plan` or `!swarm` is a
//! request to run the twin skill, and the hook answers with that one instruction. It refuses
//! nothing. A prompt it cannot read, or that carries no keyword, is empty output, and the handler
//! returns an error for nothing but a frame that is not JSON.

use super::{HookError, audit, events, events::Context};
use serde_json::Value;
use std::path::PathBuf;

/// Each keyword, and the skill it loads.
const KEYWORDS: &[(&str, &str)] = &[("plan", "ohmy-plan"), ("swarm", "ohmy-swarm")];

/// The one instruction: the keyword, then twice the skill it loads.
const INSTRUCTION: &str = "The user opened this message with the keyword `!{}`: run the `{}` skill now. Call the Skill tool for `{}` and follow it; the request is the text of the message after the keyword.";

pub(super) fn run(input: &[u8]) -> Result<Option<String>, HookError> {
    // Read without a typed struct: no field of a well-formed frame can fail this handler.
    let event: Value = serde_json::from_slice(input)?;
    let Some((keyword, skill)) = event.get("prompt").and_then(Value::as_str).and_then(detect)
    else {
        return Ok(None);
    };
    let context = Context {
        session_id: text(&event, "session_id").unwrap_or_default().to_owned(),
        cwd: text(&event, "cwd").map(PathBuf::from),
    };
    audit::record(
        &context,
        audit::Entry::Keyword {
            keyword: keyword.to_owned(),
        },
    );
    let instruction = INSTRUCTION
        .replacen("{}", keyword, 1)
        .replacen("{}", skill, 2);
    events::context("UserPromptSubmit", instruction)
}

/// The keyword a prompt opens with — after its leading blanks, the `!`, the whole word, then the
/// end or a blank, in any case — and the skill it loads.
fn detect(prompt: &str) -> Option<(&'static str, &'static str)> {
    let word = prompt.trim_start().strip_prefix('!')?;
    let word = word.split(char::is_whitespace).next()?;
    KEYWORDS
        .iter()
        .copied()
        .find(|(keyword, _)| word.eq_ignore_ascii_case(keyword))
}

/// A string field of the frame, when it is a string.
fn text<'a>(event: &'a Value, key: &str) -> Option<&'a str> {
    event.get(key).and_then(Value::as_str)
}
