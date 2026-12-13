use crate::{smoke_protocol, target::Target};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::Duration,
};
use wait_timeout::ChildExt;

pub(crate) type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Zip(#[from] zip::result::ZipError),
    #[error("package smoke failed: {0}")]
    Contract(&'static str),
    #[error("packaged process failed ({command}): {stderr}")]
    Process { command: String, stderr: String },
}

pub(crate) fn run(path: &Path, target: Target, universal: bool) -> Result<()> {
    let bytes = fs::read(path)?;
    let digest = hex::encode(Sha256::digest(&bytes));
    let temporary = tempfile::tempdir()?;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    inspect_archive(&mut archive, target, universal)?;
    let extraction = temporary.path().join("archive with spaces");
    fs::create_dir(&extraction)?;
    archive.extract(&extraction)?;
    let plugin = extraction.join("oh-my-zcode");
    let runtime = Runtime::for_package(&plugin, target, universal);
    exercise_runtime(&runtime, &plugin)?;
    let shim = (target == Target::WindowsX64)
        .then(|| guard_entry_name(target, universal))
        .flatten()
        .map(|name| extraction.join(name));
    let work = temporary.path().join("guard work");
    fs::create_dir(&work)?;
    exercise_guard(&runtime, shim.as_deref(), &work)?;
    println!("PASS sha256={digest} archive={}", path.display());
    Ok(())
}

#[derive(Debug)]
struct Runtime {
    program: PathBuf,
    launcher: Option<PathBuf>,
}

impl Runtime {
    fn for_package(plugin: &Path, target: Target, universal: bool) -> Self {
        if universal {
            Self::universal(plugin)
        } else {
            Self::native(plugin, target)
        }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        if let Some(launcher) = &self.launcher {
            command.arg(launcher);
        }
        command
    }

    fn native(plugin: &Path, target: Target) -> Self {
        Self {
            program: plugin.join("bin").join(target.executable()),
            launcher: None,
        }
    }

    fn universal(plugin: &Path) -> Self {
        Self {
            program: PathBuf::from("node"),
            launcher: Some(plugin.join("bin/launch.mjs")),
        }
    }
}

fn exercise_runtime(runtime: &Runtime, plugin: &Path) -> Result<()> {
    let version = execute(runtime, &["--version"], b"")?;
    let expected = format!("oh-my-zcode {}\n", env!("CARGO_PKG_VERSION"));
    if version != expected.as_bytes() {
        return Err(Error::Contract("unexpected binary version"));
    }
    smoke_protocol::hook(&execute(runtime, &["hook", "session_start"], b"{}")?)?;
    let requests = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n";
    smoke_protocol::mcp(&execute(runtime, &["scope-mcp"], requests)?)?;
    let plugin_path = plugin
        .to_str()
        .ok_or(Error::Contract("non-UTF8 package path"))?;
    execute(runtime, &["validate", plugin_path, "--packaged"], b"")?;
    Ok(())
}

fn exercise_guard(runtime: &Runtime, shim: Option<&Path>, work: &Path) -> Result<()> {
    exercise_guard_list(runtime)?;
    exercise_guard_refusal(runtime, work)?;
    if let Some(shim) = shim {
        exercise_windows_shim(shim, work)?;
    }
    Ok(())
}

fn exercise_guard_list(runtime: &Runtime) -> Result<()> {
    let listed = execute(runtime, &["guard", "list"], b"")?;
    let text = String::from_utf8_lossy(&listed);
    let names: Vec<&str> = text.lines().collect();
    if names.len() != 12 || !names.contains(&"nuclei") || !names.contains(&"zap.sh") {
        return Err(Error::Contract(
            "guard list did not print the twelve guarded names",
        ));
    }
    Ok(())
}

fn exercise_guard_refusal(runtime: &Runtime, work: &Path) -> Result<()> {
    let mut command = runtime.command();
    command
        .args(["guard", "nuclei", "--", "-version"])
        .current_dir(work)
        .env_remove("ZCODE_SESSION_ID");
    let output = run_child(command, b"")?;
    let refused =
        String::from_utf8_lossy(&output.stderr).starts_with("nuclei is guarded by oh-my-zcode:");
    if output.status.code() != Some(3) || !refused {
        return Err(Error::Contract(
            "guard did not refuse an unarmed launch with exit 3",
        ));
    }
    Ok(())
}

fn exercise_windows_shim(shim: &Path, work: &Path) -> Result<()> {
    let mut command = Command::new(shim);
    command.arg("--version").current_dir(work);
    let output = run_child(command, b"")?;
    let refused = String::from_utf8_lossy(&output.stderr)
        .starts_with("oh-my-zcode guard: cannot read the host's record of installed plugins");
    if output.status.code() != Some(5) || !refused {
        return Err(Error::Contract(
            "extracted guard shim did not refuse outside an installed layout with exit 5",
        ));
    }
    Ok(())
}

fn guard_entry_name(target: Target, universal: bool) -> Option<String> {
    if universal {
        let windows = Target::WindowsX64;
        return windows
            .guard_executable()
            .map(|guard| format!("oh-my-zcode/bin/{}/{guard}", windows.triple()));
    }
    target
        .guard_executable()
        .map(|guard| format!("oh-my-zcode/bin/{guard}"))
}

fn inspect_archive(
    archive: &mut zip::ZipArchive<Cursor<Vec<u8>>>,
    target: Target,
    universal: bool,
) -> Result<()> {
    inspect_entries(archive)?;
    if universal {
        inspect_universal_entries(archive)?;
    }
    if let Some(name) = guard_entry_name(target, universal)
        && !archive.file_names().any(|entry| entry == name)
    {
        return Err(Error::Contract("archive is missing the Windows guard shim"));
    }
    Ok(())
}

fn inspect_universal_entries(archive: &zip::ZipArchive<Cursor<Vec<u8>>>) -> Result<()> {
    let names: BTreeSet<_> = archive.file_names().collect();
    if !names.contains("oh-my-zcode/bin/launch.mjs") {
        return Err(Error::Contract("universal archive is missing its launcher"));
    }
    for target in Target::ALL {
        let path = format!(
            "oh-my-zcode/bin/{}/{}",
            target.triple(),
            target.executable()
        );
        if !names.contains(path.as_str()) {
            return Err(Error::Contract(
                "universal archive is missing a native runtime",
            ));
        }
    }
    Ok(())
}

fn inspect_entries(archive: &mut zip::ZipArchive<Cursor<Vec<u8>>>) -> Result<()> {
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        let path = entry
            .enclosed_name()
            .ok_or(Error::Contract("unsafe archive path"))?;
        if !path.starts_with("oh-my-zcode") || entry.is_symlink() {
            return Err(Error::Contract("archive entry outside plugin or symlink"));
        }
    }
    Ok(())
}

fn execute(runtime: &Runtime, arguments: &[&str], stdin: &[u8]) -> Result<Vec<u8>> {
    let mut command = runtime.command();
    command.args(arguments);
    let output = run_child(command, stdin)?;
    if !output.status.success() {
        return Err(Error::Process {
            command: arguments.join(" "),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Ok(output.stdout)
}

fn run_child(mut command: Command, stdin: &[u8]) -> Result<Output> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or(Error::Contract("stdin pipe unavailable"))?
        .write_all(stdin)?;
    if child.wait_timeout(Duration::from_secs(20))?.is_none() {
        child.kill()?;
        child.wait()?;
        return Err(Error::Contract("packaged process exceeded 20 seconds"));
    }
    Ok(child.wait_with_output()?)
}
