#![cfg(windows)]

use oh_my_zcode::guard::{
    BACKUP_FILE, PathKind, PathStore, STATE_FILE, UserPath, contains_dir, install_for,
    uninstall_for,
};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

const MAIN_BIN: &str = env!("CARGO_BIN_EXE_oh-my-zcode");
const SHIM_BIN: &str = env!("CARGO_BIN_EXE_oh-my-zcode-guard");
const HOPS: &str = "OH_MY_ZCODE_GUARD_HOPS";

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct StorageFixture {
    _tmp: tempfile::TempDir,
    plugins_dir: PathBuf,
    install_dir: PathBuf,
    bin_dir: PathBuf,
    guard_dir: PathBuf,
    real_dir: PathBuf,
    work_dir: PathBuf,
}

struct RunOpts<'a> {
    stdin: Option<&'a [u8]>,
    session: Option<&'a str>,
}

impl StorageFixture {
    fn new(universal: bool, register: bool) -> Result<Self, Box<dyn std::error::Error>> {
        let tmp = tempfile::tempdir()?;
        let plugins_dir = tmp.path().join("plugins");
        let install_dir = plugins_dir
            .join("cache")
            .join("unknoownu")
            .join("oh-my-zcode")
            .join(env!("CARGO_PKG_VERSION"));
        let guard_dir = plugins_dir
            .join("data")
            .join("oh-my-zcode@unknoownu")
            .join("guard");
        let real_dir = tmp.path().join("real");
        let work_dir = tmp.path().join("work");
        for dir in [&guard_dir, &real_dir, &work_dir.join(".oh-my-zcode")] {
            fs::create_dir_all(dir)?;
        }
        let bin_dir = populate_install(&install_dir, universal)?;
        write_record(&plugins_dir, &install_dir, register)?;
        Ok(Self {
            _tmp: tmp,
            plugins_dir,
            install_dir,
            bin_dir,
            guard_dir,
            real_dir,
            work_dir,
        })
    }

    fn install_shim(&self, name: &str) -> std::io::Result<PathBuf> {
        let dst = self.guard_dir.join(format!("{name}.exe"));
        fs::copy(SHIM_BIN, &dst)?;
        Ok(dst)
    }

    fn install_real_cmd(&self, name: &str, body: &str) -> std::io::Result<PathBuf> {
        let dst = self.real_dir.join(format!("{name}.cmd"));
        fs::write(&dst, body)?;
        Ok(dst)
    }

    fn arm_scope(&self) -> std::io::Result<()> {
        let dir = self.work_dir.join(".oh-my-zcode").join("security");
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("active_scope.json"),
            serde_json::json!({
                "targets": ["x.example.com"],
                "env": "dev",
                "granted_at": "2020-01-01T00:00:00Z",
                "expires_at": "2099-01-01T00:00:00Z",
                "source": "invocation",
            })
            .to_string(),
        )
    }

    fn path_with_guard_first(&self) -> String {
        let dotdot = self.guard_dir.join("..").join("guard");
        format!(
            "{};{};{}",
            dotdot.display(),
            self.guard_dir.display(),
            self.real_dir.display()
        )
    }

    fn run(&self, exe: &Path, args: &[&str], opts: &RunOpts<'_>) -> std::io::Result<Output> {
        let mut cmd = Command::new(exe);
        cmd.args(args)
            .current_dir(&self.work_dir)
            .env("PATH", self.path_with_guard_first())
            .env_remove("ZCODE_SESSION_ID")
            .env_remove("ZCODE_PROJECT_DIR")
            .env_remove("SCOPE_ROOT")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(sid) = opts.session {
            cmd.env("ZCODE_SESSION_ID", sid);
        }
        if let Some(bytes) = opts.stdin {
            cmd.stdin(Stdio::piped());
            let mut child = cmd.spawn()?;
            if let Some(mut pipe) = child.stdin.take() {
                pipe.write_all(bytes)?;
            }
            child.wait_with_output()
        } else {
            cmd.stdin(Stdio::null()).output()
        }
    }
}

fn populate_install(install_dir: &Path, universal: bool) -> std::io::Result<PathBuf> {
    let bin_dir = if universal {
        let dir = install_dir.join("bin").join("x86_64-pc-windows-msvc");
        fs::create_dir_all(&dir)?;
        fs::write(install_dir.join("bin").join("launch.mjs"), "// launcher\n")?;
        dir
    } else {
        let dir = install_dir.join("bin");
        fs::create_dir_all(&dir)?;
        dir
    };
    fs::copy(MAIN_BIN, bin_dir.join("oh-my-zcode.exe"))?;
    fs::copy(SHIM_BIN, bin_dir.join("oh-my-zcode-guard.exe"))?;
    Ok(bin_dir)
}

fn write_record(plugins_dir: &Path, install_dir: &Path, register: bool) -> TestResult {
    let plugins = if register {
        vec![serde_json::json!({
            "id": "oh-my-zcode@unknoownu",
            "name": "oh-my-zcode",
            "marketplace": "unknoownu",
            "version": env!("CARGO_PKG_VERSION"),
            "installPath": install_dir,
            "installedAt": "2026-11-29T00:00:00Z",
            "scope": "user"
        })]
    } else {
        Vec::new()
    };
    fs::write(
        plugins_dir.join("installed_plugins.json"),
        serde_json::to_vec_pretty(&serde_json::json!({ "version": 1, "plugins": plugins }))?,
    )?;
    Ok(())
}

#[test]
fn shim_h5_record_errors_and_missing_binaries_in_both_layouts() -> TestResult {
    let plain = RunOpts {
        stdin: None,
        session: None,
    };
    let fx = StorageFixture::new(true, true)?;
    let shim = fx.install_shim("nuclei")?;
    fs::remove_file(fx.plugins_dir.join("installed_plugins.json"))?;
    let out = fx.run(&shim, &["--version"], &plain)?;
    assert_eq!(out.status.code(), Some(5));
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("cannot read the host's record of installed plugins; refusing")
    );

    fs::write(
        fx.plugins_dir.join("installed_plugins.json"),
        r#"{"version":2,"plugins":[]}"#,
    )?;
    assert_eq!(
        fx.run(&shim, &["--version"], &plain)?.status.code(),
        Some(5)
    );

    for universal in [true, false] {
        let fx_m = StorageFixture::new(universal, true)?;
        let shim_m = fx_m.install_shim("nuclei")?;
        let missing_bin = fx_m.bin_dir.join("oh-my-zcode.exe");
        fs::remove_file(&missing_bin)?;
        let out = fx_m.run(&shim_m, &["--version"], &plain)?;
        assert_eq!(out.status.code(), Some(5));
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("its plugin's binary is missing at"), "{err}");
        assert!(err.contains(&missing_bin.display().to_string()), "{err}");
    }
    Ok(())
}

#[test]
fn shim_h5_dormant_prints_notice_skips_own_dir_and_preserves_32bit_exit_code() -> TestResult {
    let plain = RunOpts {
        stdin: None,
        session: None,
    };
    let fx = StorageFixture::new(true, false)?;
    let shim = fx.install_shim("nuclei")?;
    fx.install_real_cmd("nuclei", "@echo REAL_DORMANT %*\r\n@exit /b 256\r\n")?;
    let out = fx.run(&shim, &["-u", "https://x.example.com"], &plain)?;
    assert_eq!(out.status.code(), Some(256), "exit 256 must not wrap to 0");
    assert!(String::from_utf8_lossy(&out.stdout).contains("REAL_DORMANT"));
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("installed without its plugin; it enforces nothing.")
    );
    Ok(())
}

#[test]
fn shim_active_enforces_unarmed_and_own_server_exception() -> TestResult {
    let fx = StorageFixture::new(true, true)?;
    let nuclei = fx.install_shim("nuclei")?;
    let semgrep = fx.install_shim("semgrep")?;
    fx.install_real_cmd("semgrep", "@echo REAL_SEMGREP %*\r\n@exit /b 0\r\n")?;

    let unarmed = fx.run(
        &nuclei,
        &["-u", "https://x.example.com"],
        &RunOpts {
            stdin: None,
            session: None,
        },
    )?;
    assert_eq!(unarmed.status.code(), Some(3));
    assert!(!fx.work_dir.join(".oh-my-zcode").join("evidence").exists());

    let own = fx.run(
        &semgrep,
        &["mcp"],
        &RunOpts {
            stdin: Some(b"rpc\n"),
            session: Some("sess_guard01"),
        },
    )?;
    assert_eq!(own.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&own.stdout).contains("REAL_SEMGREP mcp"));
    let journal = fs::read_to_string(fx.work_dir.join(".oh-my-zcode/evidence/sess_guard01.jsonl"))?;
    assert!(journal.contains("\"kind\":\"guard_pass\""));
    Ok(())
}

#[test]
fn shim_active_enforces_stdin_launch_and_journals_pass_and_refuse() -> TestResult {
    let fx = StorageFixture::new(true, true)?;
    fx.arm_scope()?;
    let nuclei = fx.install_shim("nuclei")?;
    fx.install_real_cmd("nuclei", "@echo REAL_NUCLEI %*\r\n@exit /b 7\r\n")?;

    let piped = fx.run(
        &nuclei,
        &["-u", "https://x.example.com"],
        &RunOpts {
            stdin: Some(b"x"),
            session: Some("sess_guard02"),
        },
    )?;
    assert_eq!(piped.status.code(), Some(3));
    let err = String::from_utf8_lossy(&piped.stderr);
    assert!(err.contains("Scope gate: unsupported target syntax: attack commands require one invocation without pipes, redirections or substitutions"), "{err}");
    assert!(
        err.contains(
            "Guarded by oh-my-zcode: the scope armed for this project does not cover that launch."
        ),
        "{err}"
    );

    let allowed = fx.run(
        &nuclei,
        &["-u", "https://x.example.com", "-silent"],
        &RunOpts {
            stdin: None,
            session: Some("sess_guard02"),
        },
    )?;
    assert_eq!(allowed.status.code(), Some(7));
    assert!(
        String::from_utf8_lossy(&allowed.stdout)
            .contains("REAL_NUCLEI -u https://x.example.com -silent")
    );

    let journal = fs::read_to_string(fx.work_dir.join(".oh-my-zcode/evidence/sess_guard02.jsonl"))?;
    assert!(journal.contains("\"schema\":\"oh-my-zcode/audit/v3\""));
    assert!(journal.contains("\"kind\":\"guard_pass\""));
    assert!(journal.contains("\"kind\":\"guard_refuse\""));
    Ok(())
}

#[test]
fn shim_dotted_name_and_absent_real_tool_in_native_layout() -> TestResult {
    let fx = StorageFixture::new(false, true)?;
    fx.arm_scope()?;
    let zap = fx.install_shim("zap.sh")?;
    let ffuf = fx.install_shim("ffuf")?;
    fx.install_real_cmd("zap.sh", "@echo REAL_ZAP %*\r\n@exit /b 0\r\n")?;

    let zap_out = fx.run(
        &zap,
        &["-quickurl", "https://x.example.com"],
        &RunOpts {
            stdin: None,
            session: None,
        },
    )?;
    assert_eq!(zap_out.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&zap_out.stdout)
            .contains("REAL_ZAP -quickurl https://x.example.com")
    );

    let absent = fx.run(
        &ffuf,
        &["-u", "https://x.example.com"],
        &RunOpts {
            stdin: None,
            session: None,
        },
    )?;
    assert_eq!(absent.status.code(), Some(4));
    assert!(fx.install_dir.exists());
    Ok(())
}

/// In-memory stand-in for `HKCU\Environment\Path`: these tests never touch the registry.
struct MemoryPath(Option<UserPath>);

impl PathStore for MemoryPath {
    fn read(&mut self) -> std::io::Result<Option<UserPath>> {
        Ok(self.0.clone())
    }

    fn write(&mut self, value: &UserPath) -> std::io::Result<()> {
        self.0 = Some(value.clone());
        Ok(())
    }
}

/// A process kept running from a guard-directory image; killed and reaped on drop.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn launch(shim: &Path, cwd: &Path, path: &str, hops: Option<&str>) -> std::io::Result<Output> {
    let mut cmd = Command::new(shim);
    cmd.args(["-u", "https://x.example.com"])
        .current_dir(cwd)
        .env("PATH", path)
        .env_remove("ZCODE_SESSION_ID")
        .env_remove(HOPS)
        .stdin(Stdio::null());
    if let Some(value) = hops {
        cmd.env(HOPS, value);
    }
    cmd.output()
}

#[test]
fn shim_refuses_a_launch_loop_past_eight_hops() -> TestResult {
    let fx = StorageFixture::new(true, true)?;
    let shim = fx.install_shim("nuclei")?;
    let path = fx.path_with_guard_first();
    let looped = launch(&shim, &fx.work_dir, &path, Some("9"))?;
    assert_eq!(looped.status.code(), Some(5));
    let err = String::from_utf8_lossy(&looped.stderr);
    assert!(err.contains("launch loop") && err.contains(HOPS), "{err}");
    let eighth = launch(&shim, &fx.work_dir, &path, Some("8"))?;
    assert_eq!(
        eighth.status.code(),
        Some(3),
        "8 hops still reach the guard"
    );
    Ok(())
}

#[test]
fn two_guard_directories_on_path_end_at_the_real_tool() -> TestResult {
    let active = StorageFixture::new(true, true)?;
    let leftover = StorageFixture::new(true, false)?;
    active.arm_scope()?;
    let shim = active.install_shim("nuclei")?;
    leftover.install_shim("nuclei")?;
    fs::write(active.guard_dir.join(STATE_FILE), b"{}")?;
    fs::write(leftover.guard_dir.join(STATE_FILE), b"{}")?;
    active.install_real_cmd("nuclei", "@echo REAL_NUCLEI %*\r\n@exit /b 7\r\n")?;
    let path = format!(
        "{};{};{}",
        active.guard_dir.display(),
        leftover.guard_dir.display(),
        active.real_dir.display()
    );
    let out = launch(&shim, &active.work_dir, &path, None)?;
    assert_eq!(
        out.status.code(),
        Some(7),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("REAL_NUCLEI -u https://x.example.com"));
    Ok(())
}

const ORIGINAL_PATH: &str = r"%USERPROFILE%\bin;C:\Tools;";

fn assert_installed_beside_running_shim(
    fx: &StorageFixture,
    store: &MemoryPath,
    text: &str,
) -> TestResult {
    assert!(fx.guard_dir.join("nuclei.exe.old-1").is_file(), "{text}");
    assert!(text.contains("nuclei.exe.old-1"), "{text}");
    assert_eq!(
        fs::read(fx.guard_dir.join("nuclei.exe"))?,
        fs::read(SHIM_BIN)?
    );
    assert!(fx.guard_dir.join(STATE_FILE).is_file());
    let installed = store.0.clone().ok_or("PATH missing after install")?;
    assert_eq!(installed.kind, PathKind::ExpandSz);
    assert_eq!(contains_dir(&installed.raw, &fx.guard_dir), Some(1));
    assert!(!installed.raw.starts_with(r"\\?\"), "{}", installed.raw);
    assert!(installed.raw.ends_with(ORIGINAL_PATH));
    Ok(())
}

#[test]
fn install_and_uninstall_apply_survive_a_running_shim() -> TestResult {
    let fx = StorageFixture::new(false, true)?;
    let exe = fx.bin_dir.join("oh-my-zcode.exe");
    let original = ORIGINAL_PATH;
    let mut store = MemoryPath(Some(UserPath {
        kind: PathKind::ExpandSz,
        raw: original.to_owned(),
    }));
    let image = fx.guard_dir.join("nuclei.exe");
    fs::copy(MAIN_BIN, &image)?;
    let running = Running(
        Command::new(&image)
            .arg("scope-mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?,
    );

    let mut out = Vec::new();
    install_for(&exe, true, &mut store, &mut out)?;
    assert_installed_beside_running_shim(&fx, &store, &String::from_utf8(out)?)?;
    let aside = fx.guard_dir.join("nuclei.exe.old-1");

    let mut out = Vec::new();
    uninstall_for(&exe, true, &mut store, &mut out)?;
    let text = String::from_utf8(out)?;
    assert!(!text.contains("Uninstalled execution guard"), "{text}");
    assert!(
        text.contains("nuclei.exe.old-1") && text.contains("fully quit"),
        "{text}"
    );
    assert_eq!(store.0.as_ref().map(|p| p.raw.as_str()), Some(original));
    assert!(!image.exists() && !fx.guard_dir.join(STATE_FILE).exists());
    let backup = fx.guard_dir.join(BACKUP_FILE);
    assert!(
        backup.is_file() && text.contains("Kept the PATH backup for manual recovery"),
        "{text}"
    );

    drop(running);
    let mut out = Vec::new();
    uninstall_for(&exe, true, &mut store, &mut out)?;
    let text = String::from_utf8(out)?;
    assert!(text.contains("Uninstalled execution guard"), "{text}");
    assert!(!aside.exists() && backup.is_file());
    Ok(())
}

#[test]
fn guard_dry_run_install_status_and_clap_edges() -> TestResult {
    let fx = StorageFixture::new(false, true)?;
    let exe = fx.bin_dir.join("oh-my-zcode.exe");

    let preview = Command::new(&exe).args(["guard", "install"]).output()?;
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    let text = String::from_utf8_lossy(&preview.stdout);
    assert!(text.contains("Dry run only") && text.contains("oh-my-zcode@unknoownu"));

    let uninstall_preview = Command::new(&exe).args(["guard", "uninstall"]).output()?;
    assert!(
        uninstall_preview.status.success(),
        "{}",
        String::from_utf8_lossy(&uninstall_preview.stderr)
    );
    assert!(String::from_utf8_lossy(&uninstall_preview.stdout).contains("Dry run only"));

    let status_out = Command::new(&exe).args(["guard", "status"]).output()?;
    assert!(
        status_out.status.success(),
        "{}",
        String::from_utf8_lossy(&status_out.stderr)
    );

    let help_arg = Command::new(&exe)
        .args(["guard", "nuclei", "--", "--help"])
        .current_dir(&fx.work_dir)
        .stdin(Stdio::null())
        .output()?;
    assert_eq!(help_arg.status.code(), Some(3));

    let no_sep = Command::new(&exe)
        .args(["guard", "nuclei", "-u", "https://x.example.com"])
        .current_dir(&fx.work_dir)
        .stdin(Stdio::null())
        .output()?;
    assert_eq!(no_sep.status.code(), Some(2));
    Ok(())
}
