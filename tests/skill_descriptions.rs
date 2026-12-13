//! The host lists a skill with `description - when_to_use`, whole up to 250 UTF-16 code units, and
//! cuts above (read in the host's source at v4.0.0): every skill the plugin ships stays under the cut.

use std::{fs, path::Path};

const CUT: usize = 250;

/// One frontmatter value as the host's loader reads it: trimmed, one pair of surrounding quotes
/// stripped, trimmed again.
fn unquote(value: &str) -> String {
    let trimmed = value.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = trimmed
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return inner.trim().to_owned();
        }
    }
    trimmed.to_owned()
}

/// The length the listing measures: the description alone, or `description - when_to_use`.
fn listed_length(skill: &str) -> usize {
    let mut values: Vec<(&str, String)> = Vec::new();
    for line in skill.lines().skip(1).take_while(|line| *line != "---") {
        if let Some((key, value)) = line.split_once(": ") {
            values.push((key, unquote(value)));
        }
    }
    let value = |key: &str| {
        values
            .iter()
            .find(|(name, _)| *name == key)
            .map_or(String::new(), |(_, value)| value.clone())
    };
    let description = value("description");
    assert!(!description.is_empty(), "no description");
    let when_to_use = value("when_to_use");
    if when_to_use.is_empty() {
        description.encode_utf16().count()
    } else {
        format!("{description} - {when_to_use}")
            .encode_utf16()
            .count()
    }
}

#[test]
fn every_skill_is_listed_whole() -> Result<(), Box<dyn std::error::Error>> {
    // Given the skills the plugin ships.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("plugin/skills");
    let mut skills = fs::read_dir(&root)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()?;
    skills.sort();
    assert!(skills.len() >= 6, "the skills of the plugin");
    // When the listing's length is measured for each.
    let mut measured = Vec::new();
    for skill in &skills {
        let text = fs::read_to_string(skill.join("SKILL.md"))?;
        let length = listed_length(&text);
        measured.push(format!("{}: {length}", skill.display()));
        // Then it is shown whole: at most 250 UTF-16 code units.
        assert!(
            length <= CUT,
            "{} UTF-16 code units, the cut is {CUT}",
            measured.last().expect("the skill just measured")
        );
    }
    eprintln!("{}", measured.join("\n"));
    Ok(())
}
