mod audit;
mod events;
mod keyword;
mod plan_gate;
mod refusal;
mod security;
mod shell;
mod shell_builtins;
mod shell_expansion;
mod shell_lexer;
mod shell_parameter;
mod shell_substitution;
mod shell_wrappers;
mod source_identity;
mod sources;
mod stop;
mod targets;
mod update;

pub(crate) use audit::{record_guard_pass, record_guard_refuse};
pub use refusal::CONDUCT;
use serde::Serialize;
pub use source_identity::IdentityError;
pub(crate) use targets::{TargetError, confine_guard, has_target_grammar};

#[derive(Debug, thiserror::Error)]
pub enum HookError {
    #[error("Invalid hook input: {0}")]
    Input(#[from] serde_json::Error),
    #[error("Hook I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("Proof rejected: {0}")]
    Proof(#[from] crate::proof::ProofError),
    #[error("Scope unavailable: {0}")]
    Scope(#[from] crate::scope::ScopeError),
    #[error("Hook pattern invalid: {0}")]
    Pattern(#[from] regex::Error),
    #[error(transparent)]
    Source(#[from] IdentityError),
    #[error("Unknown hook event: {0}")]
    Event(String),
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Block {
    decision: &'static str,
    reason: String,
}

impl Block {
    fn new(reason: impl Into<String>) -> Self {
        Self {
            decision: "block",
            reason: reason.into(),
        }
    }
}

fn output(value: &impl Serialize) -> Result<Option<String>, HookError> {
    Ok(Some(serde_json::to_string(value)?))
}

/// Every handler the `hook` subcommand routes, by the name `hooks.json` registers.
type Handler = fn(&[u8]) -> Result<Option<String>, HookError>;

const HANDLERS: &[(&str, Handler)] = &[
    ("dispatch", security::dispatch),
    ("evidence", events::evidence),
    ("evidence_failure", events::evidence_failure),
    ("keyword", keyword::run),
    ("plan_gate", plan_gate::run),
    ("proof_start", events::proof_start),
    ("scope", security::scope),
    ("session_start", events::session_start),
    ("sources", sources::record),
    ("stop", stop::run),
];

pub fn run(event: &str, input: &[u8]) -> Result<Option<String>, HookError> {
    HANDLERS
        .iter()
        .find(|(name, _)| *name == event)
        .map_or_else(
            || Err(HookError::Event(event.to_owned())),
            |(_, handler)| handler(input),
        )
}
