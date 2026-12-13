use std::{
    io,
    path::{Path, PathBuf},
};

use serde::Deserialize;

use super::{ValidationError, ValidationReport, files};

#[derive(Debug, Deserialize)]
struct Command {
    description: String,
    skills: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Skill {
    name: String,
    description: String,
}

/// The one definition of `<session8>`, carried by every document that uses the placeholder: the
/// folder rule of the plan gate and the wording of the texts are one rule.
const SESSION8: &str = r#"<session8> is the eight characters after `sess_` in the session id; the model reads its id in `ZCODE_SESSION_ID`, the Bash tool's environment, for example with `echo "$ZCODE_SESSION_ID"`."#;

pub(super) fn check(root: &Path, report: &mut ValidationReport) {
    check_commands(root, report);
    check_skills(root, report);
    check_definitions(root, report);
}

fn check_commands(root: &Path, report: &mut ValidationReport) {
    let Some(paths) = report.record(files::entries(&root.join("commands"))) else {
        return;
    };
    for path in paths
        .iter()
        .filter(|path| path.extension().is_some_and(|extension| extension == "md"))
    {
        if let Some(command) = files::frontmatter::<Command>(path, report) {
            report.check(
                !command.description.trim().is_empty(),
                format!("{}: description required", path.display()),
            );
            check_delegation(path, &command, root, report);
        }
    }
}

/// A command that declares the skill of its own name holds no protocol of its own: the skill holds
/// it, and the command's body is the delegation line alone, so a second body cannot grow.
fn check_delegation(path: &Path, command: &Command, root: &Path, report: &mut ValidationReport) {
    let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) else {
        return;
    };
    let declares_itself = command
        .skills
        .as_deref()
        .is_some_and(|skills| files::list(skills).any(|skill| skill == name));
    if !declares_itself {
        return;
    }
    let skill = root.join("skills").join(name).join("SKILL.md");
    report.check(
        skill.is_file(),
        format!(
            "{}: declares its own skill, and {} is missing",
            path.display(),
            skill.display()
        ),
    );
    let delegates = report
        .text(path)
        .is_some_and(|text| body(&text) == delegation(name));
    report.check(
        delegates,
        format!(
            "{}: a command that declares its own skill holds no protocol: its body is the delegation line alone",
            path.display()
        ),
    );
}

fn delegation(name: &str) -> String {
    format!("Follow the skill `{name}` with this request: $ARGUMENTS")
}

/// The text after the closing `---` of a frontmatter, trimmed.
fn body(text: &str) -> String {
    let mut lines = text.lines();
    lines.next();
    while lines.next().is_some_and(|line| line != "---") {}
    lines.collect::<Vec<_>>().join("\n").trim().to_owned()
}

fn check_skills(root: &Path, report: &mut ValidationReport) {
    let Some(paths) = report.record(files::entries(&root.join("skills"))) else {
        return;
    };
    for path in paths.iter().filter(|path| path.is_dir()) {
        if let Some(skill) = files::frontmatter::<Skill>(&path.join("SKILL.md"), report) {
            report.check(
                path.file_name()
                    .is_some_and(|name| name == skill.name.as_str()),
                format!("{}: skill name must match its directory", path.display()),
            );
            report.check(
                !skill.description.trim().is_empty(),
                format!("{}: description required", path.display()),
            );
        }
    }
}

/// Every markdown document under the four trees that hold protocol text defines `<session8>` with
/// the one sentence when it uses the placeholder.
fn check_definitions(root: &Path, report: &mut ValidationReport) {
    let mut documents = Vec::new();
    for directory in ["commands", "skills", "agents", "docs"] {
        markdown(&root.join(directory), report, &mut documents);
    }
    for path in &documents {
        let Some(text) = report.text(path) else {
            continue;
        };
        if text.contains("<session8>") && !text.contains(SESSION8) {
            report.errors.push(format!(
                "{}: uses <session8> without carrying its one definition",
                path.display()
            ));
        }
    }
}

/// The markdown files of a tree, read recursively. A tree the plugin does not ship holds none.
fn markdown(directory: &Path, report: &mut ValidationReport, out: &mut Vec<PathBuf>) {
    let entries = match files::entries(directory) {
        Ok(entries) => entries,
        Err(ValidationError::Io { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
            return;
        }
        Err(error) => {
            report.errors.push(error.to_string());
            return;
        }
    };
    for path in entries {
        if path.is_dir() {
            markdown(&path, report, out);
        } else if path.extension().is_some_and(|extension| extension == "md") {
            out.push(path);
        }
    }
}
