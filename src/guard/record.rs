//! Strict reader for `ZCode`'s `installed_plugins.json` and installed plugin layout discovery.

use super::GuardError;
use crate::workspace;
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

const WINDOWS_TRIPLE: &str = "x86_64-pc-windows-msvc";
#[cfg(windows)]
const SHIM_EXE: &str = "oh-my-zcode-guard.exe";

/// One validated entry from `ZCode`'s `installed_plugins.json` (`marketplace.ts:139-152, 2933-2944`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct InstalledPluginRecord {
    pub(super) id: String,
    #[serde(rename = "name")]
    _name: String,
    #[serde(rename = "marketplace")]
    _marketplace: String,
    #[serde(rename = "version")]
    _version: String,
    pub(super) install_path: String,
    #[serde(rename = "installedAt")]
    _installed_at: String,
    #[serde(rename = "scope")]
    _scope: PluginScope,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum PluginScope {
    User,
    Workspace,
}

#[derive(Debug, Deserialize)]
struct InstalledPluginsFile {
    version: u64,
    plugins: Vec<InstalledPluginRecord>,
}

/// Resolved directories of an installed `ZCode` copy of this plugin.
#[derive(Debug, Clone)]
pub(super) struct InstalledLayout {
    #[cfg(windows)]
    pub(super) plugin_id: String,
    #[cfg(windows)]
    pub(super) install_root: PathBuf,
    pub(super) guard_dir: PathBuf,
    #[cfg(windows)]
    pub(super) shim_template: PathBuf,
}

/// `fs::canonicalize` answers verbatim `\\?\C:\...` paths on Windows. The guard directory goes
/// into the user `PATH`, which shells read, so it takes the plain form (`C:\...`, `\\server\...`).
fn plain_path(path: PathBuf) -> PathBuf {
    let plain = path.to_str().and_then(|text| {
        if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
            return Some(PathBuf::from(format!(r"\\{unc}")));
        }
        text.strip_prefix(r"\\?\")
            .filter(|rest| rest.as_bytes().get(1) == Some(&b':'))
            .map(PathBuf::from)
    });
    plain.unwrap_or(path)
}

/// Exact counterpart of `ZCode`'s `sanitizePluginId` (`adapters/src/plugins/helpers.ts:49-51`).
pub(super) fn sanitize_plugin_id(plugin_id: &str) -> String {
    plugin_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '@' | '-') {
                ch
            } else {
                '-'
            }
        })
        .collect()
}

/// Strictly parse `<plugins_dir>/installed_plugins.json`. Rejects missing files, bad JSON,
/// unsupported schema versions, or malformed entries rather than returning an empty list.
pub(super) fn read_installed_plugins(
    path: &Path,
) -> Result<Vec<InstalledPluginRecord>, GuardError> {
    let raw =
        fs::read_to_string(path).map_err(|_| GuardError::RecordUnreadable(path.to_owned()))?;
    let parsed: InstalledPluginsFile =
        serde_json::from_str(&raw).map_err(|_| GuardError::RecordUnreadable(path.to_owned()))?;
    if parsed.version != 1 {
        return Err(GuardError::RecordUnreadable(path.to_owned()));
    }
    Ok(parsed.plugins)
}

/// Derive plugin storage, installed record, data directory, and shim template from `exe`'s own
/// path inside `<plugins>/cache/<marketplace>/<name>/<version>/bin/[<triple>/]oh-my-zcode.exe`.
pub(super) fn locate_installed_plugin(exe: &Path) -> Result<InstalledLayout, GuardError> {
    let canonical_exe = workspace::canonical_path(exe).unwrap_or_else(|_| exe.to_path_buf());
    let (install_root, plugins_dir) = derive_roots(&canonical_exe)?;
    let record_path = plugins_dir.join("installed_plugins.json");
    let records = read_installed_plugins(&record_path)?;
    let canonical_install =
        workspace::canonical_path(&install_root).unwrap_or_else(|_| install_root.clone());
    let matches: Vec<&InstalledPluginRecord> = records
        .iter()
        .filter(|entry| same_install_path(Path::new(&entry.install_path), &canonical_install))
        .collect();
    let [record] = matches.as_slice() else {
        return Err(GuardError::InstallNotRegistered(install_root));
    };
    let guard_dir = plain_path(
        plugins_dir
            .join("data")
            .join(sanitize_plugin_id(&record.id))
            .join("guard"),
    );
    Ok(InstalledLayout {
        #[cfg(windows)]
        plugin_id: record.id.clone(),
        #[cfg(windows)]
        install_root,
        guard_dir,
        #[cfg(windows)]
        shim_template: canonical_exe.with_file_name(SHIM_EXE),
    })
}

fn derive_roots(exe: &Path) -> Result<(PathBuf, PathBuf), GuardError> {
    let bin_or_triple = exe
        .parent()
        .ok_or_else(|| GuardError::NotInstalledLayout(exe.to_path_buf()))?;
    let is_universal = bin_or_triple
        .file_name()
        .is_some_and(|name| name == WINDOWS_TRIPLE)
        && bin_or_triple
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|name| name == "bin");
    let is_native = bin_or_triple.file_name().is_some_and(|name| name == "bin");
    let install_root = if is_universal {
        ancestor(exe, 3)
    } else if is_native {
        ancestor(exe, 2)
    } else {
        None
    }
    .ok_or_else(|| GuardError::NotInstalledLayout(exe.to_path_buf()))?;
    let plugins_dir = ancestor(&install_root, 4)
        .ok_or_else(|| GuardError::NotInstalledLayout(exe.to_path_buf()))?;
    Ok((install_root, plugins_dir))
}

fn ancestor(path: &Path, steps: usize) -> Option<PathBuf> {
    let mut current = path;
    for _ in 0..steps {
        current = current.parent()?;
    }
    Some(current.to_path_buf())
}

fn same_install_path(recorded: &Path, canonical_install: &Path) -> bool {
    workspace::canonical_path(recorded).is_ok_and(|path| path == canonical_install)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locates_universal_install_layout() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let plugins = tmp.path().join("cli").join("plugins");
        let install = plugins
            .join("cache")
            .join("unknoownu")
            .join("oh-my-zcode")
            .join("4.0.0");
        let exe = install
            .join("bin")
            .join("x86_64-pc-windows-msvc")
            .join("oh-my-zcode.exe");
        fs::create_dir_all(exe.parent().expect("bin dir")).expect("create dirs");
        fs::write(&exe, b"bin").expect("exe");
        let record = serde_json::json!({
            "version": 1,
            "plugins": [{
                "id": "oh-my-zcode@unknoownu",
                "name": "oh-my-zcode",
                "marketplace": "unknoownu",
                "version": "4.0.0",
                "installPath": install,
                "installedAt": "2026-11-29T00:00:00Z",
                "scope": "user"
            }]
        });
        fs::write(
            plugins.join("installed_plugins.json"),
            serde_json::to_vec(&record).expect("json"),
        )
        .expect("write record");

        let layout = locate_installed_plugin(&exe).expect("locate universal");
        #[cfg(windows)]
        assert_eq!(layout.plugin_id, "oh-my-zcode@unknoownu");
        assert!(
            layout.guard_dir.ends_with(
                Path::new("data")
                    .join("oh-my-zcode@unknoownu")
                    .join("guard")
            )
        );
    }

    #[test]
    fn rejects_invalid_or_unknown_version_record() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("installed_plugins.json");
        fs::write(&file, r#"{"version":2,"plugins":[]}"#).expect("write");
        assert!(read_installed_plugins(&file).is_err());
        fs::write(&file, r#"{"version":1,"plugins":[{"id":"a"}]}"#).expect("write");
        assert!(read_installed_plugins(&file).is_err());
    }
}
