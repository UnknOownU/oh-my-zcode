import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import test from "node:test";

const binary = resolve(process.env.OHMY_ZCODE_BIN ?? "target/debug/oh-my-zcode" + (process.platform === "win32" ? ".exe" : ""));
const conductMatch = readFileSync(resolve("src/hook/refusal.rs"), "utf8")
  .match(/pub const CONDUCT: &str = "([^"]+)";/);
assert.ok(conductMatch, "CONDUCT constant not found in src/hook/refusal.rs");
const CONDUCT = conductMatch[1];

function workspace(t, scoped = false) {
  const root = mkdtempSync(join(tmpdir(), "hook-security-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  if (scoped) {
    const directory = join(root, ".oh-my-zcode", "security");
    mkdirSync(directory, { recursive: true });
    writeFileSync(join(directory, "active_scope.json"), JSON.stringify({
      targets: ["x.example.com"], env: "dev", source: "invocation",
      granted_at: "2020-01-01T00:00:00Z", expires_at: "2099-01-01T00:00:00Z",
    }));
  }
  return root;
}

function hook(root, event, body) {
  const result = spawnSync(binary, ["hook", event], {
    input: JSON.stringify({ cwd: root, session_id: "security-review", ...body }),
    encoding: "utf8", timeout: 10000,
  });
  assert.equal(result.status, 0, result.stderr);
  const parsed = result.stdout ? JSON.parse(result.stdout) : null;
  if (parsed?.reason !== undefined) {
    if (event === "scope") {
      assert.ok(parsed.reason.endsWith(CONDUCT), `scope refusal missing conduct line: ${parsed.reason}`);
      const collapsed = parsed.reason.trim().replace(/\s+/g, " ");
      assert.ok(collapsed.length <= 500, `collapsed scope refusal exceeds 500 code units (${collapsed.length})`);
    } else {
      assert.ok(!parsed.reason.includes(CONDUCT), `non-scope (${event}) refusal must not carry conduct line`);
    }
  }
  return parsed;
}

const unsupported = [
  "exec nuclei -u https://evil.test", "bash -c 'exec nuclei -u https://evil.test'",
  "timeout 10 nuclei -u https://evil.test", "env -C /tmp nuclei -u https://evil.test",
  "sudo -R / nuclei -u https://evil.test", "powershell -EncodedCommand bgB1AGMAbABlAGkA",
  "powershell -ec bgB1AGMAbABlAGkA", "cmd /c call nuclei -u https://evil.test",
  "nu{cl,zz}ei -u https://evil.test", "python -m sqlmap -u https://evil.test",
  "builtin exec nuclei -u https://evil.test", "cmd /c n^uclei -u https://evil.test",
  'powershell -Command "Start-Process nuclei"',
  "echo ${X:-`nuclei`}",
  "echo ${arr[$(nuclei)]}",
  "echo ${A:-$(echo $(nuclei))}",
  "echo $(echo ${X:-$(nuclei)})",
  "echo " + "${".repeat(40),
  "echo ${x:-'$(nuclei)'}",
  "echo ${x:-'`nuclei`'}",
  "echo \"${x:-'$(nuclei)'}\"",
  "echo ${x:-'}'$(nuclei)'}'}",
  "echo ${x:-'`nuclei`'}'}",
  "echo \"${x:-'}'$(nuclei)'}'}\"",
  "echo \"${x:-$(case a in a) nuclei;; esac)}\"",
  "echo $(case a in a) nuclei;; esac)",
  "echo ${x:-a {b}c}",
  "echo \"${x:-a {b}c}\"",
  "echo \"${x:-'`nuclei`'}'}\"",
  "echo \"$(case a in a) nuclei;; esac)\"",
  "echo \"$(echo x # )\nnuclei\n)\"",
  "echo \"$(cat <<'EOF'\nnuclei\nEOF\n)\"",
  "echo ${x:-a{b}; echo RAN; d}",
  "echo ${x:-a\\{}; echo RAN; b}",
  "echo \"${x:-a\\{}\"; echo RAN; b}",
  "echo ${x:-$(echo {})}; echo RAN; c}",
  "echo ${x:-<(nuclei)}",
  "echo ${x:->(nuclei)}",
  "echo ${x:-a <(nuclei)}",
  "echo ${x:-<(env nuclei)}",
  "echo ${x:-<(bash -c 'nuclei')}",
  "y=${x:-<(nuclei)}",
  "echo ${x:-${y:-<(nuclei)}}",
  "echo ${x:-\\${y}}; echo RAN; x}",
  "echo \"${x:-\\${y}}\"; echo RAN; x}",
  "echo \"${x:-'text'}\"",
  "echo \"${x:-(none)}\"",
  "echo $#; nuclei -u https://x.test",
  "echo $(echo hi)#; nuclei -u https://x.test",
  "echo `echo hi`#; nuclei -u https://x.test",
  "x=; echo ${x}#; nuclei -u https://x.test",
  "echo $((1+2))#; nuclei -u https://x.test",
  "echo $(echo hi)#| nuclei -u https://x.test",
  "echo \"$(echo x \\\n# )\nnuclei\n)\"",
  "echo \"$(\\\ncase a in a) nuclei;; esac)\"",
  "echo \"$(grep -c case file)\"",
  "echo \"$(echo select)\"",
  "echo \"$(select a in x y; do break; done)\"",
  "echo \"${v@Q}\"",
  "echo \"${v@U}\"",
  "echo \"${v@E}\"",
  "v='$(nuclei)'; echo \"${v@A}\"",
  "echo \"${@@P}\"",
  "echo \"${!n@P}\"",
  "v='$(nuclei)'; echo \"${!n@P}\"",
  "set -- '$(nuclei)'; echo \"${11@P}\"",
  "pre_one=1; echo \"${!pre@}\"",
  "x='u@h'; echo \"${x//@/ at }\"",
  "echo \"${a[@]@P}\"",
  "echo \"${a[*]@P}\"",
  "v='$(nuclei)'; echo \"${a[0]@P}\"",
  "v='$(nuclei)'; echo \"${v@P}\"",
  "v='$(nuclei)'; y=; echo \"${y:-${v@P}}\"",
  "echo \"$(echo `case a in a) nuclei;; esac` x)\"",
  "echo ''#; nuclei -u https://x.test",
  "echo \"\"#; nuclei -u https://x.test",
  "''#; nuclei -u https://x.test",
  "echo hi > ''#; nuclei -u https://x.test",
  "cat <<< ''#; nuclei -u https://x.test",
  "cat <<'EOF'\n''#; nuclei -u https://x.test\nEOF",
  "echo ''\\\n#; nuclei -u https://x.test",
  "echo <(echo hi)#; nuclei -u https://x.test",
  "echo <\\\n(echo hi)#; nuclei -u https://x.test",
  "echo hi\r#; nuclei -u https://x.test",
  "echo hi\u00a0#; nuclei -u https://x.test",
  "echo C:\\\n#; nuclei -u https://x.test",
  "cd C:\\Users\\x\\\n#; nuclei -u https://x.test",
  "x=C:\\\n#; nuclei -u https://x.test",
  "echo $\"\"#; nuclei -u https://x.test",
  "echo hi;''#; nuclei -u https://x.test",
  "echo \"$(ca\\\nse a in a) nuclei -u https://x.test;; esac)\"",
  "echo $(c\\\nase a in a) nuclei -u https://x.test;; esac)",
  "echo \"${x:-\u0085}\"",
  "echo \"${x:-\u009b}\"",
  "echo \"${x:-\u0080}\"",
  "cat <(case a in a) nuclei;; esac)",
  "echo \"`C:\\`\\`; nuclei -u https://x.test; echo ` # \\`\"",
  "echo \"`# \\`\nnuclei -u https://x.test; echo ` # \\`\"",
  "echo \"$(echo \"`# \\`\nnuclei -u https://x.test; echo ` # \\`\")\"",
  "echo \"`# \\`\necho ok; echo ` # \\`\"",
  "n='a[$(nuclei) 0]'; echo $((n))",
  "n='a[$(nuclei) 0]'; let x=n",
  "n='a[$(nuclei) 0]'; (( n ))",
  "n='a[$(nuclei) 0]'; echo $[n]",
  "n='a[$(nuclei) 0]'; printf '%d\\n' $((n))",
  "n='a[$(nuclei) 0]'; echo $((n=n))",
  "n='a[$(nuclei) 0]'; !(( n ))",
  "n='a[$(nuclei) 0]'; if true; then (( n )); fi",
  "echo $((nuclei))",
  "(( nuclei ))",
  "echo \"${arr[n]}\"",
  "echo \"${arr[$(nuclei)]}\"",
  "declare arr[n]=1",
  "printf -v 'arr[n]' 1",
  "read 'arr[n]'",
  "n='a[$(nuclei) 0]'; test -v 'arr[n]'",
  "n='a[$(nuclei) 0]'; x=hello; echo \"${x:n}\"",
  "n='a[$(nuclei) 0]'; echo \"${!n}\"",
  "n='a[$(nuclei) 0]'; printf -v \"$n\" 1",
  "n='a[$(nuclei) 0]'; read \"$n\"",
  "n='a[$(nuclei) 0]'; declare -i y=n",
  "trap 'nuclei' DEBUG; echo done",
  "trap \"nuclei\" EXIT",
  "trap -- 'nuclei' DEBUG",
  "builtin trap 'nuclei' DEBUG",
  "command trap 'nuclei' DEBUG",
  "time trap 'nuclei' DEBUG",
  "if true; then trap 'nuclei' DEBUG; fi",
  "declare -a 'x=([1+$(nuclei)]=2)'",
  "f() ( local -a 'x=([1+$(nuclei)]=2)' ); f",
  "readonly -a 'x=([1+$(nuclei)]=2)'",
  "export 'x=([1+$(nuclei)]=2)'",
  "n='a[$(nuclei) 0]'; echo \"${#:n}\"",
  "echo \"${arr[0]@P}\"",
  "read -t 5 var",
  "!((x))",
  "cat <<'EOF'\nif ((a & 1) === 0) {\nEOF",
  "cat <<'EOF'\nfor ((i=0; i<3; i++)); do echo $i; done\nEOF",
  "f() { local -a 'x=([1+$(nuclei)]=2)'; }; f",
  "echo \"$((1+2); nuclei)\"",
  "echo ${x:-$((1+2); nuclei)}",
  "echo \"${x:-$((1+2); nuclei)}\"",
  "printf -va[n] '%s' x",
  "n='a[$(nuclei) 0]'; printf -va[n] '%s' x",
  "x=y; y='$(nuclei)'; echo \"${!x@P}\"",
  "unset 'arr[n]'",
  "a=(); n='a[$(nuclei) 0]'; unset 'a[n]'",
  "set -- '$(nuclei)'; echo \"${1@P}\"",
  "set -- 1 2 3 4 5 6 7 8 9 '$(nuclei)'; echo \"${10@P}\"",
  "n='a[$(nuclei) 0]'; declare \"x$n=1\"",
  "declare x=\"$(echo ok)\"",
  "declare x=\"$y\"",
  "local x=\"$(echo ok)\"",
  "v='$(nuclei)'; echo \"${v@E}\"",
  "n=v; v='$(nuclei)'; echo \"${!n@P}\"",
  "a=('$(nuclei)' b); echo \"${a[@]@P}\"",
  "a=('$(nuclei)' b); echo \"${a[*]@P}\"",
  "a=('$(nuclei)' b); echo \"${a[0]@P}\"",
  "echo \"${x:-${arr[n]}}\"",
  "x=hello; echo \"${x:-${x:n}}\"",
  "echo \"${x:-${!n}}\"",
  "n='a[$(nuclei) 0]'; echo \"${x:-${#:n}}\"",
  "n='a[$(nuclei -u https://x.test) 0]'; (\\\n( n ))",
  "n='a[$(nuclei -u https://x.test) 0]'; echo \"$(\\\n( n ))\"",
  "n='a[$(nuclei -u https://x.test) 0]'; echo \"${x:-$(\\\n( n ))}\"",
  "n='a[$(nuclei -u https://x.test) 0]'; echo \"$( (\\\n( n )) )\"",
  "n='a[$(nuclei -u https://x.test) 0]'; if true; then (\\\n( n )); fi",
  "n='a[$(nuclei -u https://x.test) 0]'; echo $\\\n[n]",
  "n='a[$(nuclei -u https://x.test) 0]'; echo $\\\n[n+1]",
  "n='a[$(nuclei -u https://x.test) 0]'; printf '%d\\n' $\\\n[n]",
  "n='a[$(nuclei -u https://x.test) 0]'; echo $\\\n(( n ))",
  "n='a[$(nuclei -u https://x.test) 0]'; echo \"$(( n )\\\n)\"",
  "n='a[$(nuclei -u https://x.test) 0]'; echo $(( n )\\\n)",
  "n='a[$(nuclei -u https://x.test) 0]'; echo \"${x:-$(( n )\\\n)}\"",
  "n='a[$(nuclei -u https://x.test) 0]'; echo <( (( n )) ; echo ok )",
  "n='a[$(nuclei -u https://x.test) 0]'; echo >( (( n )) ; echo ok )",
  "n='a[$(nuclei -u https://x.test) 0]'; cat <(let x=n; echo hi)",
  "n='a[$(nuclei -u https://x.test) 0]'; echo <( (\\\n( n )) )",
  "n='a[$(nuclei -u https://x.test) 0]'; o=i; declare \"-$o\" x; x=\"$n\"; echo \"$x\"",
  "n='a[$(nuclei -u https://x.test) 0]'; p=v; printf \"-$p\" \"$n\" 1",
  "n='a[$(nuclei -u https://x.test) 0]'; o=v; printf \"-$o\" 'a[n]' 1",
  "n='a[$(nuclei -u https://x.test) 0]'; o=v; printf -v out \"-$o\" \"$n\" 1",
  "n='a[$(nuclei -u https://x.test) 0]'; f=-v; printf \"$f\" \"$n\" 1",
  "f=-v; printf \"$f\" 'a[n]' 1",
  "n='a[$(nuclei -u https://x.test) 0]'; f=-v; printf -v out \"$f\" \"$n\" 1",
  "n='a[$(nuclei -u https://x.test) 0]'; t=-v; test \"$t\" \"$n\"",
  "n='a[$(nuclei -u https://x.test) 0]'; t=-v; test ! \"$t\" \"$n\"",
  "n='a[$(nuclei -u https://x.test) 0]'; p='('; q=')'; t=-v; test \"$p\" \"$t\" \"$n\" \"$q\"",
  "fmt='%s\\n'; printf \"$fmt\" ok",
  "printf -v out \"$fmt\" ok",
  "f=v; printf -- \"-$f\" ok",
  "n='a[$(nuclei -u https://x.test) 0]'; read -t\"$n\" x <<< y",
  "a=1; b=1; test \"$a\" = \"$b\"",
  "n='a[$(nuclei -u https://x.test) 0]'; test \"$n\" -eq 0",
  "! ".repeat(1600) + "echo hi",
  "> ".repeat(1600) + "echo hi",
  "if ".repeat(1600) + "true; then echo hi; fi",
  "! ".repeat(34) + "echo hi",
  "> file ".repeat(34) + "echo hi",
  "> ".repeat(67) + "echo hi",
];
for (const command of unsupported) {
  test(`unauthorized execution: ${command}`, t => {
    assert.equal(hook(workspace(t), "scope", { tool_input: { command } })?.decision, "block");
  });
}

for (const command of ["exec grep nuclei README.md", "timeout 10 echo nuclei",
  "env -C /tmp grep nuclei README.md", "sudo -R / grep nuclei README.md",
  "cmd /c call echo nuclei", "python -m pytest -q",
  "echo \"probe array expansion: ${PIPESTATUS[0]}\"",
  "echo \"${x:-$y}\"",
  "echo \"${a:-${b:-c}}\"",
  "echo \"${#arr[@]}\"",
  "echo \"${x%.txt}\"",
  "echo \"${x:-a;b}\"",
  "echo \"${x//&/and}\"",
  "echo \"${x:-<none>}\"",
  "echo \"${XDG_CACHE_HOME:-~/.cache}\"",
  "echo \"${name:-trouvé}\"",
  "echo \"${x:1&3}\"",
  "echo \"$(echo cassette)\"",
  "echo \"$(echo a#b)\"",
  "echo \"$(cat <<< word)\"",
  "echo \"$(grep -c 'case' file)\"",
  "echo \"$((1+2))#y\"",
  "echo \"$(echo x)#y\"",
  "echo $#",
  "pre_one=1; echo \"${!pre*}\"",
  "echo \"${*:2}\"",
  "echo \"${x^}\"",
  "echo \"${x^^[a-z]}\"",
  "echo \"${x:?msg}\"",
  "echo ''# x",
  "echo \"$(echo ''#)\"",
  "echo \"\"#; echo ok",
  "echo <(echo hi)#suffix",
  "echo \"$(echo <(echo hi)#)\"",
  "echo \"$(echo a\u00a0case b)\"",
  "echo \"$(echo x\u00a0# )\necho ok\n)\"",
  "echo \"$(cat <<\\\n< word)\"",
  "echo \"$(echo $\\\n{x:-a<<b})\"",
  "comm <(sort a) <(sort b)",
  "cat <(head -n 5 file)",
  "echo hi # nuclei -u https://x.test",
  "# nuclei -u https://x.test",
  "echo hi;\n# nuclei -u https://x.test",
  "echo hi >#; nuclei -u https://x.test",
  "( # nuclei -u https://x.test\n)",
  "n='a[$(nuclei -u https://x.test) 0]'; (\n( n ))",
  "! ".repeat(33) + "echo hi",
  "> file ".repeat(33) + "echo hi",
  "> ".repeat(66) + "echo hi",
  "printf -- -v x",
  "echo \"$(echo $((1<<2)))\"",
  "echo \"$(echo $\\\n(( 1<<2 )) ; echo ok )\"",
  "echo \"$(echo '`')\"",
  "t='`'; echo `echo \"$t\"`",
  "cat <<<(echo hi)",
  "var=ok; printf '%s\\n' \"$var\"",
  "printf -vout '%s' x",
  "printf -v 'a[0]' '%s' x",
  "var=ok; printf -v out '%s' \"$var\"",
  "x=ok; test \"$x\"",
  "x=; test -z \"$x\"",
  "a=1; test ! \"$a\"",
  "declare +i x",
  "declare +x foo",
  "echo \"${#:1+2}\"",
  "declare -a x",
  "export PATH=\"$PATH:/bin\"",
  "readonly -a arr",
  "echo $((1+2))",
  "echo $[3*4]",
  "(( 1+2 ))",
  "let x=1+2",
  "x=hello; echo \"${x:1:2}\"",
  "declare -a arr",
  "printf -v out '%s' x",
  "read -r a b <<< \"$line\"",
  "test -v 'a[0]'",
  "unset x",
  "unset -v 'a[0]'",
  "grep -c 'a[0-9]' file",
  "echo \"$(( 1 > 2 ? 3 : 4 ))\"",
  "echo \"${a[0]}\"",
  "echo \"${a[@]}\"",
  "echo \"${@:2}\""]) {
  test(`benign execution control: ${command}`, t => {
    assert.equal(hook(workspace(t), "scope", { tool_input: { command } }), null);
  });
}

for (const command of ["nmap evil.example.com", "nuclei -l evil-hosts.txt",
  'nuclei -u h"tt"ps://evil.example/path', 'curl h"tt"ps://evil.example/path',
  "nuclei -u https://x.example.com -u evil.example.com",
  "nuclei -u https://x.example.com -l targets.txt", "nmap x.example.com evil.example.com",
  "curl https://x.example.com https://evil.example.com",
  "nuclei -u https://x.example.com/${TARGET}",
  "comm <(sort a) <(sort b)",
  "cat <(head -n 5 file)",
  "cat < <(sort a)",
  "echo hi > >(cat)"]) {
  test(`unproven target: ${command}`, t => {
    const output = hook(workspace(t, true), "scope", { tool_input: { command } });
    assert.equal(output?.decision, "block");
    assert.equal(output.updatedInput, undefined);
  });
}

for (const command of ["nmap x.example.com", "nuclei -u https://x.example.com",
  "nuclei -u https://x.example.com -silent", 'curl h"tt"ps://x.example.com/path', "grep nuclei README.md"]) {
  test(`supported scoped target: ${command}`, t => {
    assert.equal(hook(workspace(t, true), "scope", { tool_input: { command } }), null);
  });
}

for (const prompt of ["[ohmy-redteam review] run nmap against evil.example.com",
  "[ohmy-redteam review] check https://x.example.com and evil.example.com"]) {
  test(`unproven dispatch target: ${prompt}`, t => {
    assert.equal(hook(workspace(t, true), "dispatch", { tool_input: { prompt } })?.decision, "block");
  });
}

test("explicit scoped dispatch is accepted", t => {
  assert.equal(hook(workspace(t, true), "dispatch", {
    tool_input: { prompt: "[ohmy-redteam review] inspect https://x.example.com" },
  }), null);
});

test("ordinary untagged dispatch remains untouched", t => {
  assert.equal(hook(workspace(t), "dispatch", {
    tool_input: { prompt: "Explain nuclei against evil.example.com" },
  }), null);
});

for (const tool of ["nuclei", "semgrep", "sqlmap", "nmap", "ffuf", "nikto", "naabu", "subfinder", "katana", "hydra", "zap-baseline", "zap.sh"]) {
  test(`known attack tool needs authority: ${tool}`, t => {
    assert.equal(hook(workspace(t), "scope", { tool_input: { command: tool } })?.decision, "block");
  });
}

for (const [fetched, cited] of [
  ["https://example.test/Admin?Token=ABC", "https://example.test/admin?token=abc"],
  ["https://example.test/Admin", "http://example.test/Admin"],
  ["https://example.test/Admin", "https://www.example.test/Admin"],
  ["https://example.test/Admin", "https://example.test/Admin/"],
  ["https://arxiv.org/pdf/2503.13657v2.pdf", "https://arxiv.org/abs/2503.13657"],
  ["https://example.test/Admin?", "https://example.test/Admin"],
]) {
  test(`distinct cited resource: ${fetched} -> ${cited}`, t => {
    const root = workspace(t);
    hook(root, "sources", { tool_input: { url: fetched }, tool_response: { output: "read" } });
    assert.equal(hook(root, "stop", { last_assistant_message: `${cited}\nSOURCES: VERIFIED` })?.decision, "block");
  });
}

test("source identity preserves standard host case and document fragment equivalence", t => {
  const root = workspace(t);
  hook(root, "sources", { tool_input: { url: "HTTPS://EXAMPLE.test/Admin?Token=ABC#first" }, tool_response: { output: "read" } });
  assert.equal(hook(root, "stop", { last_assistant_message: "https://example.test/Admin?Token=ABC#second\nSOURCES: VERIFIED" }), null);
});

test("overlapping permitted URL prefixes do not become bare dispatch hosts", t => {
  assert.equal(hook(workspace(t, true), "dispatch", {
    tool_input: { prompt: "[ohmy-redteam review] inspect https://x.example.com/a and https://x.example.com/aevil.example.com" },
  }), null);
});
