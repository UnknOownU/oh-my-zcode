//! Pure Windows `PATH` list editing that preserves trailing semicolons, empty entries,
//! duplicates, and `%VAR%` references verbatim.

use super::find;
use std::path::Path;

/// Canonical comparison key for a Windows `PATH` entry (used for matching only, never written).
pub(super) fn normalize_entry(entry: &str) -> String {
    let trimmed = entry.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(trimmed);
    let slashed = unquoted.replace('/', "\\");
    let stripped = if slashed.len() > 3 {
        slashed.trim_end_matches('\\')
    } else {
        slashed.as_str()
    };
    stripped.to_ascii_lowercase()
}

/// True when `entry` names the same directory as `guard_dir` (by normalized spelling or file id).
pub(super) fn entry_matches(entry: &str, guard_dir: &Path) -> bool {
    if entry.trim().is_empty() {
        return false;
    }
    let guard_str = guard_dir.to_string_lossy();
    if normalize_entry(entry) == normalize_entry(&guard_str) {
        return true;
    }
    let unquoted = entry
        .trim()
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(entry.trim());
    find::same_dir(Path::new(unquoted), guard_dir)
}

/// Return the 1-based position of `guard_dir` in a raw `;`-delimited Windows `PATH`, if present.
pub fn contains_dir(raw_path: &str, guard_dir: &Path) -> Option<usize> {
    raw_path
        .split(';')
        .enumerate()
        .find_map(|(idx, entry)| entry_matches(entry, guard_dir).then_some(idx + 1))
}

/// Prepend `guard_dir` at position 1, removing any earlier occurrence of `guard_dir` while
/// leaving every other segment (including empty segments, trailing `;`, and duplicates) intact.
pub fn prepend_dir(raw_path: Option<&str>, guard_dir: &Path) -> String {
    let guard_str = guard_dir.to_string_lossy();
    let Some(existing) = raw_path else {
        return guard_str.into_owned();
    };
    if existing.is_empty() {
        return guard_str.into_owned();
    }
    let mut parts: Vec<&str> = Vec::new();
    parts.push(&guard_str);
    for segment in existing.split(';') {
        if !entry_matches(segment, guard_dir) {
            parts.push(segment);
        }
    }
    parts.join(";")
}

/// Remove every occurrence of `guard_dir`, leaving all other segments (trailing `;`, empty
/// segments, duplicates, `%VAR%` references) byte-for-byte unchanged.
pub fn remove_dir(raw_path: &str, guard_dir: &Path) -> (String, bool) {
    let mut kept = Vec::new();
    let mut removed = false;
    for segment in raw_path.split(';') {
        if entry_matches(segment, guard_dir) {
            removed = true;
        } else {
            kept.push(segment);
        }
    }
    (kept.join(";"), removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn prepend_and_remove_preserve_trailing_semicolon_duplicates_and_vars() {
        let guard =
            PathBuf::from(r"C:\Users\alice\.zcode\cli\plugins\data\oh-my-zcode@unknoownu\guard");
        let original = r"%USERPROFILE%\.local\bin;C:\Tools;C:\Tools;;";
        let installed = prepend_dir(Some(original), &guard);
        assert_eq!(
            installed,
            r"C:\Users\alice\.zcode\cli\plugins\data\oh-my-zcode@unknoownu\guard;%USERPROFILE%\.local\bin;C:\Tools;C:\Tools;;"
        );
        assert_eq!(contains_dir(&installed, &guard), Some(1));

        // Re-installing after another tool prepended moves guard back to position 1 cleanly.
        let shifted = format!(r"C:\NewTool;{installed}");
        assert_eq!(contains_dir(&shifted, &guard), Some(2));
        let reinstalled = prepend_dir(Some(&shifted), &guard);
        assert_eq!(
            reinstalled,
            r"C:\Users\alice\.zcode\cli\plugins\data\oh-my-zcode@unknoownu\guard;C:\NewTool;%USERPROFILE%\.local\bin;C:\Tools;C:\Tools;;"
        );

        // Uninstall keeps entries added by other installers and preserves trailing semicolons.
        let (uninstalled, changed) = remove_dir(&reinstalled, &guard);
        assert!(changed);
        assert_eq!(
            uninstalled,
            r"C:\NewTool;%USERPROFILE%\.local\bin;C:\Tools;C:\Tools;;"
        );
        assert_eq!(contains_dir(&uninstalled, &guard), None);
    }

    #[test]
    fn matches_case_and_trailing_slash_variants() {
        let guard = PathBuf::from(r"C:\Data\oh-my-zcode@unknoownu\guard");
        let raw = r"C:\A;c:/data/oh-my-zcode@unknoownu/guard\;C:\B;";
        assert_eq!(contains_dir(raw, &guard), Some(2));
        let (after, changed) = remove_dir(raw, &guard);
        assert!(changed);
        assert_eq!(after, r"C:\A;C:\B;");
    }
}
