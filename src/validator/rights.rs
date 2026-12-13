use std::collections::BTreeSet;

use super::{ValidationReport, agents::Agent, files};

const ALL: &str = "Read, Grep, Glob, Bash, Write, Edit, WebFetch, WebSearch, TodoWrite";
const JUDGE: &str = "Read, Grep, Glob, Bash, WebFetch, WebSearch, TodoWrite";
const READER: &str = "Read, Grep, Glob, WebFetch, WebSearch, TodoWrite";
const NO_WRITE: &str = "Write, Edit";

/// The tools each agent holds: its name, its `tools` and its `disallowedTools` (empty: none).
/// The host enforces rights per agent only at whole-tool granularity, so this table is the whole
/// of an agent's rights; a new agent is one row here.
const RIGHTS: &[(&str, &str, &str)] = &[
    ("builder", ALL, ""),
    ("verifier", ALL, ""),
    ("plan-writer", ALL, ""),
    ("scaffold-writer", ALL, ""),
    ("reviewer", JUDGE, NO_WRITE),
    ("plan-critic", JUDGE, NO_WRITE),
    ("scaffold-critic", JUDGE, NO_WRITE),
    ("source-verifier", JUDGE, NO_WRITE),
    ("finding-verifier", JUDGE, NO_WRITE),
    ("council-analyst", JUDGE, NO_WRITE),
    ("council-skeptic", JUDGE, NO_WRITE),
    ("council-strategist", JUDGE, NO_WRITE),
    ("council-explorer", READER, NO_WRITE),
    ("council-innovator", READER, NO_WRITE),
    ("explorer", "Read, Grep, Glob, TodoWrite", NO_WRITE),
    (
        "draft-writer",
        "Read, Grep, Glob, Write, Edit, TodoWrite",
        "",
    ),
    ("vision", "Read", NO_WRITE),
];

/// An agent holds exactly the tools of its row, in any order.
pub(super) fn check(agent: &Agent, report: &mut ValidationReport) {
    let name = agent.name.as_str();
    let Some(&(_, tools, disallowed)) = RIGHTS.iter().find(|(row, _, _)| *row == name) else {
        report.errors.push(format!(
            "{name}: no row in the rights table (src/validator/rights.rs); every agent has one"
        ));
        return;
    };
    for (field, actual, expected) in [
        ("tools", agent.tools.as_deref(), tools),
        (
            "disallowedTools",
            agent.disallowed_tools.as_deref(),
            disallowed,
        ),
    ] {
        let actual = set(actual.unwrap_or_default());
        let expected = set(expected);
        let missing = expected.difference(&actual).collect::<Vec<_>>();
        let extra = actual.difference(&expected).collect::<Vec<_>>();
        report.check(
            missing.is_empty() && extra.is_empty(),
            format!(
                "{name}: {field} differs from its row in the rights table: missing {missing:?}, extra {extra:?}"
            ),
        );
    }
}

fn set(field: &str) -> BTreeSet<&str> {
    files::list(field).collect()
}
