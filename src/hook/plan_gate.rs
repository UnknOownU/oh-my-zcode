//! The plan gate (`PreToolUse` for `Write|Edit`): while a plan folder of this session holds a
//! `plan.md` that is not PLAN READY, a write that would land outside `.oh-my-zcode\` of the read
//! root is refused. It is a guardrail on the model's own file writes, not a security boundary: the
//! shell and the subagents are outside it.

use super::{Block, HookError, audit, events::Context, output};
use crate::workspace;
use serde::Deserialize;
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

/// The two exits of every refusal: the plan is finished, or the user retires it.
const EXITS: &str = "Two ways out: bring the plan to PLAN READY by continuing the plan protocol; or, if the user abandoned the plan, the user deletes or renames the plan folder — never you.";
const OPEN_PLAN: &str =
    "a plan of this session is not PLAN READY, so no file outside .oh-my-zcode may be written";
const NO_PATH: &str = "this tool call carries no file path, so the gate cannot read where the write lands; write the file with Write or Edit, whose calls carry the path";
const EMPTY_PATH: &str = "the path is empty: the gate cannot say where the write lands";
#[cfg(windows)]
const ROOT_OR_DRIVE_RELATIVE: &str = "the gate cannot locate this path with certainty: a path with a root but no drive lands on the current drive of the writing process, and one with a drive but no root lands in the directory that process holds on that drive; the gate reads neither — write the path as an absolute path";
#[cfg(windows)]
const DOT_OR_SPACE: &str = "a component of the path ends in a dot or a space: Windows resolves it to another name and the gate cannot say where the write lands; write the name without it";
const NO_DIRECTORY: &str =
    "no directory of this path exists, so the gate cannot say where the write lands";
/// Rule S: the status line, and the lines of the plan it is read among.
const STATUS: &str = "**Status**:";
const READY: &str = "PLAN READY";
const STATUS_LINES: usize = 20;

#[derive(Debug, Deserialize)]
struct Event {
    #[serde(flatten)]
    context: Context,
    #[serde(default)]
    tool_input: PathInput,
}

#[derive(Debug, Default, Deserialize)]
struct PathInput {
    #[serde(default)]
    file_path: Option<String>,
}

/// What the gate says of one `file_path`: where the write lands, or the clause of its refusal.
enum Landing {
    Inside,
    Outside(PathBuf),
    Refused(&'static str),
}

pub(super) fn run(input: &[u8]) -> Result<Option<String>, HookError> {
    let event: Event = serde_json::from_slice(input)?;
    // An id without the suffix matches no folder: nothing is armed, and nothing is read.
    let Some(suffix) = session_suffix(&event.context.session_id) else {
        return Ok(None);
    };
    let root = event.context.read_root()?;
    let open = open_plans(&root, &suffix)?;
    if open.is_empty() {
        return Ok(None);
    }
    decide(&event, &root, &open)
}

/// The `_` and the eight characters after `sess_` that end the name of every plan folder of a
/// session; `None` for an id of any other shape, which matches no folder.
fn session_suffix(session_id: &str) -> Option<String> {
    let id = session_id.strip_prefix("sess_")?;
    let eight: String = id.chars().take(8).collect();
    (eight.chars().count() == 8).then_some(format!("_{eight}"))
}

/// The plan folders of the session, in name order, whose `plan.md` holds an open plan.
fn open_plans(root: &Path, suffix: &str) -> Result<Vec<PathBuf>, HookError> {
    let mut open = Vec::new();
    for path in entries(root)? {
        if of_session(&path, suffix) && !settled(&path.join("plan.md")) {
            open.push(path);
        }
    }
    open.sort();
    Ok(open)
}

/// The entries of the plans directory of the root; a directory that does not exist holds none.
fn entries(root: &Path) -> Result<Vec<PathBuf>, HookError> {
    let plans = root.join(".oh-my-zcode").join("plans");
    match fs::read_dir(&plans) {
        Ok(read) => Ok(read
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<Result<Vec<_>, _>>()?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.into()),
    }
}

/// Whether a folder's name ends with the session's suffix.
fn of_session(path: &Path, suffix: &str) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(suffix))
}

/// Whether a folder's `plan.md` holds nothing open: READY by rule S, or absent. A `plan.md` that
/// cannot be read holds an open plan.
fn settled(plan: &Path) -> bool {
    let text = match fs::read_to_string(plan) {
        Ok(text) => text,
        Err(error) => return error.kind() == io::ErrorKind::NotFound,
    };
    text.lines()
        .take(STATUS_LINES)
        .find_map(|line| line.strip_prefix(STATUS))
        .is_some_and(|value| value.trim() == READY)
}

/// The `file_path` of the call as the model wrote it, cut for the journal; empty when absent.
fn written(event: &Event) -> String {
    audit::truncate(
        event.tool_input.file_path.as_deref().unwrap_or_default(),
        200,
    )
}

fn decide(event: &Event, root: &Path, open: &[PathBuf]) -> Result<Option<String>, HookError> {
    let exempt = workspace::canonical_path(&root.join(".oh-my-zcode"))?;
    match event.tool_input.file_path.as_deref() {
        None => block(event, NO_PATH, "", open),
        Some("") => block(event, EMPTY_PATH, "", open),
        Some(file_path) => judge(event, file_path, &exempt, open),
    }
}

fn judge(
    event: &Event,
    file_path: &str,
    exempt: &Path,
    open: &[PathBuf],
) -> Result<Option<String>, HookError> {
    match landing(file_path, &event.context.cwd()?, exempt) {
        Landing::Inside => {
            audit::record(
                &event.context,
                audit::Entry::PlanPass {
                    path: written(event),
                },
            );
            Ok(None)
        }
        Landing::Outside(target) => block(
            event,
            OPEN_PLAN,
            &format!(
                "This write would land on {}, outside {}. ",
                display(&target),
                display(exempt)
            ),
            open,
        ),
        Landing::Refused(clause) => block(event, clause, "", open),
    }
}

/// One refusal, composed here alone: the gate, the clause, the two exits, then what is open.
fn block(
    event: &Event,
    clause: &str,
    detail: &str,
    open: &[PathBuf],
) -> Result<Option<String>, HookError> {
    let folders = open
        .iter()
        .map(|folder| display(folder))
        .collect::<Vec<_>>();
    audit::record(
        &event.context,
        audit::Entry::PlanBlock {
            reason: clause.to_owned(),
            path: written(event),
        },
    );
    output(&Block::new(format!(
        "Plan gate: {clause}. {EXITS} {detail}Open plan: {}.",
        folders.join("; ")
    )))
}

/// Where a `file_path` lands. A form Windows resolves elsewhere is refused outright; otherwise a
/// relative path is joined to the working directory, the nearest ancestor that exists is
/// canonicalized, and the components below it are resolved onto it — never assembled as text.
fn landing(file_path: &str, cwd: &Path, exempt: &Path) -> Landing {
    let path = Path::new(file_path);
    if let Some(clause) = windows_refusal(path) {
        return Landing::Refused(clause);
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    let Some((ancestor, below)) = nearest_existing(&absolute) else {
        return Landing::Refused(NO_DIRECTORY);
    };
    // No component below the ancestor exists, so none is a link: `..` and `.` resolve by name, as
    // the system resolves them once the directories are created. An empty tail is the ancestor.
    let target = below.components().fold(ancestor, |mut target, component| {
        match component {
            Component::ParentDir => {
                target.pop();
            }
            Component::CurDir => {}
            part => target.push(part),
        }
        target
    });
    if target.starts_with(exempt) {
        Landing::Inside
    } else {
        Landing::Outside(target)
    }
}

/// The forms Windows resolves to another place than they read: a component that ends in a dot or
/// a space (V), then a root without a drive or a drive without a root (P).
#[cfg(windows)]
fn windows_refusal(path: &Path) -> Option<&'static str> {
    if ends_in_dot_or_space(path) {
        Some(DOT_OR_SPACE)
    } else if root_or_drive_relative(path) {
        Some(ROOT_OR_DRIVE_RELATIVE)
    } else {
        None
    }
}

/// A Unix path names its file exactly: a trailing dot or space is part of the name, and a path
/// with a root is absolute, so no form is refused.
#[cfg(not(windows))]
fn windows_refusal(_path: &Path) -> Option<&'static str> {
    None
}

#[cfg(windows)]
fn ends_in_dot_or_space(path: &Path) -> bool {
    path.components().any(|component| match component {
        Component::Normal(name) => name
            .to_str()
            .is_some_and(|name| name.ends_with('.') || name.ends_with(' ')),
        _ => false,
    })
}

/// A path with a root but no drive (`\name`), or with a drive but no root (`C:name`).
#[cfg(windows)]
fn root_or_drive_relative(path: &Path) -> bool {
    let prefixed = matches!(path.components().next(), Some(Component::Prefix(_)));
    !path.is_absolute() && (path.has_root() || prefixed)
}

/// The canonical form of the longest leading part of `target` that exists, and the components
/// below it. Any error of canonicalization reads as "absent": the walk goes up one component.
fn nearest_existing(target: &Path) -> Option<(PathBuf, PathBuf)> {
    let parts: Vec<_> = target.components().map(Component::as_os_str).collect();
    (1..=parts.len()).rev().find_map(|kept| {
        let lead = parts
            .iter()
            .take(kept)
            .fold(PathBuf::new(), |path, part| path.join(part));
        let below = parts
            .iter()
            .skip(kept)
            .fold(PathBuf::new(), |path, part| path.join(part));
        fs::canonicalize(lead)
            .ok()
            .map(|canonical| (canonical, below))
    })
}

/// A path as the model reads it: canonical, without the verbatim prefix Windows adds.
fn display(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        text.into_owned()
    }
}
