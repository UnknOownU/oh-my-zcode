//! Thin Windows execution-guard shim (`oh-my-zcode-guard.exe`).
//!
//! Installed under `<plugin data dir>\guard\<tool>.exe` (one copy per guarded name). Holds no
//! authorization rules and links no plugin library: it reads `ZCode`'s `installed_plugins.json`
//! relative to its own directory, resolves the current plugin binary, and delegates to
//! `oh-my-zcode.exe guard --guard-dir <guard_dir> <name> -- <args...>`. It shares only the
//! `PATH` lookup source with the plugin (`src/guard/find.rs`).

#[cfg(windows)]
#[path = "guard/find.rs"]
mod find;

#[cfg(windows)]
mod imp {
    use serde::Deserialize;
    use std::env;
    use std::ffi::OsString;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const EXIT_NOT_FOUND: i32 = 4;
    const EXIT_RECORD_ERROR: i32 = 5;
    /// Guard shims passed so far by this launch chain; each shim raises it on the child it starts.
    const HOPS_VAR: &str = "OH_MY_ZCODE_GUARD_HOPS";
    const MAX_HOPS: u32 = 8;

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Record {
        id: String,
        #[serde(rename = "name")]
        _name: String,
        #[serde(rename = "marketplace")]
        _marketplace: String,
        #[serde(rename = "version")]
        _version: String,
        install_path: String,
        #[serde(rename = "installedAt")]
        _installed_at: String,
        #[serde(rename = "scope")]
        _scope: Scope,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "lowercase")]
    enum Scope {
        User,
        Workspace,
    }

    #[derive(Deserialize)]
    struct InstalledPlugins {
        version: u64,
        plugins: Vec<Record>,
    }

    enum Lookup {
        Active(PathBuf),
        Dormant,
        RecordError,
    }

    /// One intercepted launch: the guarded name, its guard directory, arguments and next hop count.
    struct Launch {
        name: String,
        guard_dir: PathBuf,
        args: Vec<OsString>,
        hops: u32,
    }

    impl Launch {
        fn command(&self, program: &Path) -> Command {
            let mut command = Command::new(program);
            command.env(HOPS_VAR, self.hops.to_string());
            command
        }
    }

    pub(super) fn run() -> i32 {
        let Ok(exe) = env::current_exe() else {
            return refuse_record();
        };
        let Some((name, guard_dir, plugin_id, plugins_dir)) = parse_location(&exe) else {
            return refuse_record();
        };
        let hops = env::var(HOPS_VAR)
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(0);
        if hops > MAX_HOPS {
            eprintln!(
                "oh-my-zcode guard: launch loop: {name} passed through more than {MAX_HOPS} guard shims ({HOPS_VAR}={hops}); refusing"
            );
            return EXIT_RECORD_ERROR;
        }
        let launch = Launch {
            name,
            guard_dir,
            args: env::args_os().skip(1).collect(),
            hops: hops + 1,
        };
        match lookup_plugin(&plugins_dir, &plugin_id) {
            Lookup::RecordError => refuse_record(),
            Lookup::Dormant => run_dormant(&launch),
            Lookup::Active(install_path) => run_active(&launch, &install_path),
        }
    }

    fn parse_location(exe: &Path) -> Option<(String, PathBuf, String, PathBuf)> {
        let name = tool_name(exe)?;
        let (guard_dir, plugin_id, plugins_dir) = storage_dirs(exe)?;
        Some((name, guard_dir, plugin_id, plugins_dir))
    }

    fn tool_name(exe: &Path) -> Option<String> {
        let file_name = exe.file_name()?.to_str()?;
        Some(strip_exe_suffix(file_name).to_owned())
    }

    fn storage_dirs(exe: &Path) -> Option<(PathBuf, String, PathBuf)> {
        let guard_dir = exe.parent()?;
        let id_dir = guard_dir.parent()?;
        let data_dir = id_dir.parent()?;
        if data_dir.file_name() != Some(std::ffi::OsStr::new("data")) {
            return None;
        }
        let plugin_id = id_dir.file_name()?.to_str()?.to_owned();
        let plugins_dir = data_dir.parent()?;
        Some((
            guard_dir.to_path_buf(),
            plugin_id,
            plugins_dir.to_path_buf(),
        ))
    }

    fn strip_exe_suffix(file_name: &str) -> &str {
        match file_name.rsplit_once('.') {
            Some((head, ext)) if ext.eq_ignore_ascii_case("exe") => head,
            _ => file_name,
        }
    }

    fn sanitize_id(id: &str) -> String {
        id.chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '@' | '-') {
                    ch
                } else {
                    '-'
                }
            })
            .collect()
    }

    fn lookup_plugin(plugins_dir: &Path, plugin_id: &str) -> Lookup {
        let Ok(raw) = fs::read_to_string(plugins_dir.join("installed_plugins.json")) else {
            return Lookup::RecordError;
        };
        let Ok(parsed) = serde_json::from_str::<InstalledPlugins>(&raw) else {
            return Lookup::RecordError;
        };
        if parsed.version != 1 {
            return Lookup::RecordError;
        }
        let matches: Vec<&Record> = parsed
            .plugins
            .iter()
            .filter(|entry| sanitize_id(&entry.id) == plugin_id)
            .collect();
        match matches.as_slice() {
            [] => Lookup::Dormant,
            [one] => Lookup::Active(PathBuf::from(&one.install_path)),
            _ => Lookup::RecordError,
        }
    }

    fn run_active(launch: &Launch, install_path: &Path) -> i32 {
        let bin = if install_path.join("bin").join("launch.mjs").is_file() {
            install_path
                .join("bin")
                .join("x86_64-pc-windows-msvc")
                .join("oh-my-zcode.exe")
        } else {
            install_path.join("bin").join("oh-my-zcode.exe")
        };
        if !bin.is_file() {
            eprintln!(
                "oh-my-zcode guard: its plugin's binary is missing at {}; refusing",
                bin.display()
            );
            return EXIT_RECORD_ERROR;
        }
        let status = launch
            .command(&bin)
            .arg("guard")
            .arg("--guard-dir")
            .arg(&launch.guard_dir)
            .arg(&launch.name)
            .arg("--")
            .args(&launch.args)
            .status();
        match status {
            Ok(status) => status.code().unwrap_or(1),
            Err(err) => {
                eprintln!(
                    "oh-my-zcode guard: cannot start its plugin's binary {}: {err}; refusing",
                    bin.display()
                );
                EXIT_RECORD_ERROR
            }
        }
    }

    fn run_dormant(launch: &Launch) -> i32 {
        eprintln!(
            "oh-my-zcode guard: installed without its plugin; it enforces nothing. To remove it, delete {} and remove that directory from your user PATH, by hand: the plugin's own uninstall command is gone.",
            launch.guard_dir.display()
        );
        let skip = std::slice::from_ref(&launch.guard_dir);
        let Some(real) = super::find::find_next_on_path(&launch.name, skip) else {
            eprintln!(
                "oh-my-zcode guard: real tool not found on PATH: {}",
                launch.name
            );
            return EXIT_NOT_FOUND;
        };
        match launch.command(&real).args(&launch.args).status() {
            Ok(status) => status.code().unwrap_or(1),
            Err(err) => {
                eprintln!("oh-my-zcode guard: cannot start {}: {err}", real.display());
                1
            }
        }
    }

    fn refuse_record() -> i32 {
        eprintln!(
            "oh-my-zcode guard: cannot read the host's record of installed plugins; refusing"
        );
        EXIT_RECORD_ERROR
    }
}

#[cfg(not(windows))]
mod imp {
    pub(super) fn run() -> i32 {
        eprintln!("oh-my-zcode guard: shim is only supported on Windows");
        1
    }
}

fn main() {
    std::process::exit(imp::run());
}
