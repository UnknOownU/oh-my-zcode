import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import test from "node:test";

const ext = process.platform === "win32" ? ".exe" : "";
const binary = resolve(process.env.OHMY_ZCODE_BIN ?? `target/debug/oh-my-zcode${ext}`);
const shimBinary = join(dirname(binary), `oh-my-zcode-guard${ext}`);

test("guard list prints the twelve canonical attack tool names", () => {
  const result = spawnSync(binary, ["guard", "list"], { encoding: "utf8", timeout: 10000 });
  assert.equal(result.status, 0, result.stderr);
  const names = result.stdout.trim().split(/\r?\n/);
  assert.equal(names.length, 12);
  assert.ok(names.includes("nuclei"));
  assert.ok(names.includes("semgrep"));
  assert.ok(names.includes("zap.sh"));
});

test("guard refuses every listed tool when no scope is armed, ignoring SCOPE_ROOT", (t) => {
  const list = spawnSync(binary, ["guard", "list"], { encoding: "utf8" });
  const names = list.stdout.trim().split(/\r?\n/);
  const unarmed = mkdtempSync(join(tmpdir(), "guard-unarmed-"));
  const armedElsewhere = mkdtempSync(join(tmpdir(), "guard-scope-root-"));
  t.after(() => {
    rmSync(unarmed, { recursive: true, force: true });
    rmSync(armedElsewhere, { recursive: true, force: true });
  });
  mkdirSync(join(armedElsewhere, ".oh-my-zcode", "security"), { recursive: true });
  writeFileSync(
    join(armedElsewhere, ".oh-my-zcode", "security", "active_scope.json"),
    JSON.stringify({
      targets: ["x.example.com"], env: "dev", source: "invocation",
      granted_at: "2020-01-01T00:00:00Z", expires_at: "2099-01-01T00:00:00Z",
    }),
  );
  for (const name of names) {
    const result = spawnSync(binary, ["guard", name, "--", "--version"], {
      cwd: unarmed,
      env: { ...process.env, SCOPE_ROOT: armedElsewhere, ZCODE_PROJECT_DIR: armedElsewhere },
      stdio: ["ignore", "pipe", "pipe"],
      encoding: "utf8",
      timeout: 10000,
    });
    assert.equal(result.status, 3, `${name}: ${result.stderr}`);
    assert.match(result.stderr, new RegExp(`^${name.replace(".", "\\.")} is guarded by oh-my-zcode:`));
  }
});

test("guard requires '--' separator and refuses unknown tool names with exit 2", () => {
  const missingSep = spawnSync(binary, ["guard", "nuclei", "--version"], {
    stdio: ["ignore", "pipe", "pipe"],
    encoding: "utf8",
  });
  assert.equal(missingSep.status, 2);
  assert.match(missingSep.stderr, /^oh-my-zcode guard: usage: guard <name> -- <args\.\.\.>/);
  const unknown = spawnSync(binary, ["guard", "not-an-attack-tool", "--"], {
    stdio: ["ignore", "pipe", "pipe"],
    encoding: "utf8",
  });
  assert.equal(unknown.status, 2);
  assert.match(unknown.stderr, /^oh-my-zcode guard: unknown guarded tool name 'not-an-attack-tool'/);
});

test("guard install dry-run refuses development build outside installed ZCode layout (or unsupported off Windows)", () => {
  const result = spawnSync(binary, ["guard", "install"], {
    stdio: ["ignore", "pipe", "pipe"],
    encoding: "utf8",
  });
  assert.equal(result.status, 1);
  if (process.platform === "win32") {
    assert.match(result.stderr, /not inside an installed ZCode plugin layout/);
  } else {
    assert.match(result.stderr, /only supported on Windows/);
  }
});

test("SessionStart injects GUARD notice on Windows when ZCODE_PLUGIN_DATA guard is absent, never off Windows", (t) => {
  const dataDir = mkdtempSync(join(tmpdir(), "guard-plugin-data-"));
  const workDir = mkdtempSync(join(tmpdir(), "guard-session-work-"));
  t.after(() => {
    rmSync(dataDir, { recursive: true, force: true });
    rmSync(workDir, { recursive: true, force: true });
  });
  const result = spawnSync(binary, ["hook", "session_start"], {
    cwd: workDir,
    input: JSON.stringify({ cwd: workDir, source: "startup" }),
    env: { ...process.env, ZCODE_PLUGIN_DATA: dataDir },
    encoding: "utf8",
    timeout: 10000,
  });
  assert.equal(result.status, 0, result.stderr);
  const ctx = JSON.parse(result.stdout).hookSpecificOutput.additionalContext;
  if (process.platform === "win32") {
    assert.match(ctx, /GUARD oh-my-zcode:/);
    assert.match(ctx, /guard install --apply/);
  } else {
    assert.doesNotMatch(ctx, /GUARD oh-my-zcode:/);
  }
});

if (process.platform === "win32") {
  test("Windows shim intercepts bare names including dotted zap.sh via PATH without touching user PATH", (t) => {
    const root = mkdtempSync(join(tmpdir(), "guard-win-shim-"));
    t.after(() => rmSync(root, { recursive: true, force: true }));
    const plugins = join(root, "plugins");
    const install = join(plugins, "cache", "unknoownu", "oh-my-zcode", "4.0.0");
    const binDir = join(install, "bin", "x86_64-pc-windows-msvc");
    const guardDir = join(plugins, "data", "oh-my-zcode@unknoownu", "guard");
    const realDir = join(root, "real");
    const workDir = join(root, "work");
    for (const dir of [binDir, guardDir, realDir, workDir]) mkdirSync(dir, { recursive: true });
    writeFileSync(join(install, "bin", "launch.mjs"), "// launcher\n");
    copyFileSync(binary, join(binDir, "oh-my-zcode.exe"));
    copyFileSync(shimBinary, join(binDir, "oh-my-zcode-guard.exe"));
    copyFileSync(shimBinary, join(guardDir, "zap.sh.exe"));
    writeFileSync(join(realDir, "zap.sh.cmd"), "@echo REAL_ZAP_OK %*\r\n");
    writeFileSync(
      join(plugins, "installed_plugins.json"),
      JSON.stringify({
        version: 1,
        plugins: [{
          id: "oh-my-zcode@unknoownu", name: "oh-my-zcode", marketplace: "unknoownu",
          version: "4.0.0", installPath: install, installedAt: "2026-11-29T00:00:00Z", scope: "user",
        }],
      }),
    );
    const childEnv = Object.fromEntries(
      Object.entries(process.env).filter(([k]) => k.toLowerCase() !== "path"),
    );
    childEnv.PATH = `${guardDir};${realDir};${process.env.PATH ?? ""}`;

    // Unarmed via Node spawnSync(shell: false) with bare dotted name `zap.sh`
    const refused = spawnSync("zap.sh", ["-quickurl", "https://x.example.com"], {
      cwd: workDir, env: childEnv, stdio: ["ignore", "pipe", "pipe"], encoding: "utf8",
    });
    assert.equal(refused.status, 3, refused.stderr);
    assert.match(refused.stderr, /^zap\.sh is guarded by oh-my-zcode:/);

    // Arm scope -> bare `zap.sh` reaches real tool
    mkdirSync(join(workDir, ".oh-my-zcode", "security"), { recursive: true });
    writeFileSync(
      join(workDir, ".oh-my-zcode", "security", "active_scope.json"),
      JSON.stringify({
        targets: ["x.example.com"], env: "dev", source: "invocation",
        granted_at: "2020-01-01T00:00:00Z", expires_at: "2099-01-01T00:00:00Z",
      }),
    );
    const allowed = spawnSync("zap.sh", ["-quickurl", "https://x.example.com"], {
      cwd: workDir, env: childEnv, stdio: ["ignore", "pipe", "pipe"], encoding: "utf8",
    });
    assert.equal(allowed.status, 0, allowed.stderr);
    assert.match(allowed.stdout, /REAL_ZAP_OK -quickurl https:\/\/x\.example\.com/);
  });
}
