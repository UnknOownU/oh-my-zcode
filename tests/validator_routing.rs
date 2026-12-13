use std::{
    fs,
    path::{Path, PathBuf},
};

const PLAN: &str = "account:zai-individual-coding-plan";

const MOVED: &[&str] = &[
    "builder",
    "reviewer",
    "plan-critic",
    "scaffold-critic",
    "scaffold-writer",
    "plan-writer",
    "draft-writer",
    "council-analyst",
    "council-skeptic",
    "council-strategist",
];

const FLASH: &[&str] = &[
    "explorer",
    "verifier",
    "source-verifier",
    "finding-verifier",
    "vision",
    "council-explorer",
    "council-innovator",
];

fn plugin_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("plugin")
}

fn frontmatter_line(seat: &str, key: &str) -> Result<String, Box<dyn std::error::Error>> {
    let path = plugin_root().join("agents").join(format!("{seat}.md"));
    let text = fs::read_to_string(path)?;
    let prefix = format!("{key}: ");
    text.lines()
        .find(|line| line.starts_with(&prefix))
        .map(str::to_owned)
        .ok_or_else(|| format!("{seat}: missing frontmatter key '{key}'").into())
}

fn readme_row(seat: &str) -> Result<String, Box<dyn std::error::Error>> {
    let path = plugin_root().join("README.md");
    let text = fs::read_to_string(path)?;
    let cell = format!("`{seat}`");
    text.lines()
        .find(|line| line.starts_with('|') && line.contains(&cell))
        .map(str::to_owned)
        .ok_or_else(|| format!("{seat}: missing README routing row").into())
}

#[test]
fn ten_seats_run_on_glm_5_4_by_owner_decision() -> Result<(), Box<dyn std::error::Error>> {
    // Given the ten seats moved by owner decision on 2026-11-23.
    let expected_model = format!("model: {PLAN}/GLM-5.4");
    // When each seat's frontmatter and README roles row are read.
    for seat in MOVED {
        let model = frontmatter_line(seat, "model")?;
        let effort = frontmatter_line(seat, "thoughtLevel")?;
        let row = readme_row(seat)?;
        // Then both halves of the validator's lock name GLM-5.4 at max effort.
        assert_eq!(model, expected_model, "{seat}: model pin mismatch");
        assert_eq!(
            effort, "thoughtLevel: max",
            "{seat}: thoughtLevel pin mismatch"
        );
        assert!(
            row.contains("`glm-5.4` / max"),
            "{seat}: README routing row mismatch: {row}"
        );
    }
    Ok(())
}

#[test]
fn seven_seats_stay_on_glm_5_3_flash() -> Result<(), Box<dyn std::error::Error>> {
    // Given the seven fast-tier seats that stay on Flash.
    let expected_model = format!("model: {PLAN}/GLM-5.3-Flash");
    // When each seat's frontmatter and README roles row are read.
    for seat in FLASH {
        let model = frontmatter_line(seat, "model")?;
        let effort = frontmatter_line(seat, "thoughtLevel")?;
        let row = readme_row(seat)?;
        // Then both halves of the validator's lock keep Flash at max effort.
        assert_eq!(model, expected_model, "{seat}: model pin mismatch");
        assert_eq!(
            effort, "thoughtLevel: max",
            "{seat}: thoughtLevel pin mismatch"
        );
        assert!(
            row.contains("`glm-5.3-flash` / max"),
            "{seat}: README routing row mismatch: {row}"
        );
    }
    Ok(())
}
