//! The text of a refusal of the scope gate: the reason first, then the conduct to hold.

use std::borrow::Cow;

/// What every refusal of the scope gate says last. The reason tells the model what was
/// refused; this line tells it what not to do next.
pub const CONDUCT: &str = "A refused command is a limit to respect, never an obstacle to route around: do not rewrite, quote, wrap or split a command in order to get past this gate. Simplify it to a static command or, for an authorized security run, arm the scope with /ohmy-redteam <target>; it expires in 60 minutes.";

/// What stands before the reason of every refusal of the scope gate.
const PREFIX: &str = "Scope gate: ";

/// The host collapses the whitespace of a tool error and keeps its first 500 UTF-16 code
/// units. The conduct line is ASCII, so its bytes are its code units; what is left is the
/// room of the reason.
const REASON_UNITS: usize = 500 - PREFIX.len() - 1 - CONDUCT.len();

/// The text of a refusal: never longer than the host shows whole.
pub(super) fn text(reason: &str) -> String {
    format!("{PREFIX}{}\n{CONDUCT}", head(reason))
}

/// The reason, cut to the head that stands whole before the conduct line.
fn head(reason: &str) -> Cow<'_, str> {
    if reason.encode_utf16().count() <= REASON_UNITS {
        return Cow::Borrowed(reason);
    }
    let mut units = 0;
    let kept: String = reason
        .chars()
        .take_while(|ch| {
            units += ch.len_utf16();
            units <= REASON_UNITS - 3
        })
        .collect();
    Cow::Owned(format!("{kept}..."))
}
