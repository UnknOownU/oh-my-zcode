# PROJECT KNOWLEDGE BASE

**Generated:** 2026-09-23 by init-deep — **Refreshed:** 2026-12-13 against the 4.0.0 tree (`release/4.0.0`).

## OVERVIEW
Evidence-gated pipeline plugin for ZCode ("BetterZcode"): 17 sealed agents, 6 commands, 8 skills, 5 mechanical hook gates (proof, sources, security/scope, plan, stop) plus a Windows execution-level guard for the twelve recognized attack tools. Rust workspace (edition 2024, toolchain 1.96.0) + markdown plugin assets + Node contract tests at root + uv-managed Python publish pipeline.

## STRUCTURE
```
./
├── src/        # Rust runtime: hook gates, scope MCP server, proof engine, plugin validator, execution guard
├── plugin/     # shipped plugin assets: manifest, hooks wiring, launcher, agents/commands/skills/docs
├── xtask/      # packaging & quality crate (package/universal/smoke/quality)
├── tests/      # cargo integration tests against the lib (per module; 20 files)
├── scripts/    # uv Python: Pages marketplace assembly + verification
├── docs/       # rust-development.md — the dev command guide (single file)
├── test_*.mjs  # Node contract suites: spawn the compiled binary (11 files)
└── marketplace.json  # source marketplace entry → ./plugin
```

## WHERE TO LOOK
| Task | Location | Notes |
|------|----------|-------|
| Change gate/hook behavior | `src/hook/` | table dispatch (`HANDLERS`) in `src/hook.rs`; wire events in `plugin/hooks/hooks.json` |
| Fail-closed hook contract | `src/validator/hooks.rs` | `scope`, `dispatch`, `plan_gate` must set `onError: "deny"` (`FAIL_CLOSED`) |
| Proof/receipt logic | `src/proof/` | pairing + snapshot invariants in `test_proof_gate*.mjs` |
| Scope model & MCP server | `src/scope/`, `src/mcp/` | |
| Execution-level guard (Windows) | `src/guard.rs` + `src/guard/`, `src/guard_shim.rs` | `guard` subcommand + second bin `oh-my-zcode-guard`; `test_guard.mjs`; the session-start notice (`src/guard/state.rs`) names a shim missing, altered or unreadable |
| Plan gate / keyword hook | `src/hook/plan_gate.rs`, `src/hook/keyword.rs` | twin skills `plugin/skills/ohmy-{plan,swarm}/` |
| Plugin tree validation | `src/validator/` | run via `cargo run --locked -- validate plugin` |
| Agent rights | `src/validator/rights.rs` | one `RIGHTS` row per agent (`tools` + `disallowedTools`); a new agent needs its row |
| Agents / commands / skills | `plugin/{agents,commands,skills}/` | markdown prompt assets (instructions only) |
| Packaging & smoke | `xtask/src/` | per-target archives; `smoke` exercises the shipped runtime |
| Release/Pages pipeline | `scripts/*.py` + `.github/workflows/pages.yml` | uv-managed |
| CI | `.github/workflows/native.yml` | quality → package matrix → universal → smokes → publish |
| Dev commands | `docs/rust-development.md` | canonical list, matches CI |

## CODE MAP
Refs re-measured 2026-12-13 with ripgrep across src/xtask/tests: Rust lines naming the symbol, definition included (`rg --type rust`); generic names (`run`, `scope`, `parse`, `start`…) are counted by their path-qualified uses.

| Symbol | Type | Location | Refs | Role |
|--------|------|----------|------|------|
| `hook::run` | fn | src/hook.rs:80 | 11 | sole hook entry; routes the 10 handlers of 6 lifecycle events |
| `HANDLERS` | const | src/hook.rs:67 | 2 | handler table: the names `hooks.json` registers → fn |
| `HookError` | enum | src/hook.rs:27 | 54 | error union threading through hook submodules |
| `security::{scope, dispatch}` | fn | src/hook/security.rs:54,130 | 5 | PreToolUse gates: Bash scope + agent dispatch confinement |
| `shell::analyze` | fn | src/hook/shell.rs:20 | 4 | parses shell into invocations; detects wrapper attacks |
| `refusal::CONDUCT` | const | src/hook/refusal.rs:7 | 7 | conduct line closing every scope-gate refusal |
| `plan_gate::run`/`keyword::run` | fn | src/hook/plan_gate.rs:52, keyword.rs:16 | 5 | plan gate (Write\|Edit) + `!plan`/`!swarm` keyword hook |
| `ValidatedScope` | struct | src/scope.rs:61 | 20 | authorization grant: targets/env/expiry; `permits_host/url` |
| `read_scope` | fn | src/scope.rs:115 | 15 | loads/validates scope file; used by hook + MCP + tests |
| `mcp::run` | fn | src/mcp.rs:30 | 2 | line-delimited JSON-RPC stdio server |
| `mcp::wire::parse` | fn | src/mcp/wire.rs:44 | 2 | frame parsing; 1 MiB frame cap |
| `ProofContext` | struct | src/proof.rs:21 | 20 | per-tool identity driving receipt lifecycle |
| `ProofError` | enum | src/proof.rs:31 | 63 | most-referenced type in src/ |
| `proof::evaluate` | fn | src/proof/evaluation.rs:93 | 36 | verifies a Claim against journal + snapshots |
| `proof::Claim`/`Policy` | enum/struct | src/proof/policy.rs:8,60 | 46 | claim taxonomy; defines what PASS requires |
| `proof::records::{start,finish,fail,close_turn}` | fn | src/proof/records.rs:10-140 | 34 | receipt lifecycle |
| `proof::Fingerprint` | struct | src/proof/snapshot.rs:26 | 11 | source/artifact fingerprint; unchanged = PASS condition |
| `validator::validate` | fn | src/validator.rs:100 | 55 | validates plugin tree/archive; entry for CLI + 4 test files |
| `workspace::{resolve_read_root, session_key, …}` | fn | src/workspace.rs:10-81 | 44 | root resolution + session keying |
| `guard::GUARDED_NAMES` | const | src/guard/names.rs:4 | 14 | the twelve guarded attack-tool names (`guard list`) |
| `guard::run_exec` | fn | src/guard/rule.rs:112 | 3 | `guard <name> -- <args>`: refuse unarmed, else launch the real tool |
| `guard_shim` `main()` | fn | src/guard_shim.rs:253 | bin | Windows shim: resolves the installed plugin binary, delegates to `guard` |
| `launch.mjs` `main()`/`runtimeTarget()` | fn | plugin/bin/launch.mjs:50,14 | 7 sites | Node bridge: picks platform binary, spawns Rust exe |
| `xtask package::run`/`manifests::bake` | fn | xtask/src/package.rs:61, manifests.rs:79 | 5 | bakes manifests + binary (+ Windows guard shim) into immutable archive |
| `xtask smoke::run` | fn | xtask/src/smoke.rs:29 | 2 | re-exercises shipped runtime end-to-end, guard included |
| `xtask::Target`/`metrics::check` | enum/fn | xtask/src/target.rs:4, metrics.rs:206 | 42 | 5 platform triples; complexity gate |

## CONVENTIONS
- Every cargo invocation carries `--locked` (Cargo.lock committed).
- Toolchain pinned 1.96.0 (rustfmt/clippy/rust-analyzer components); edition 2024, resolver 3.
- Clippy `all = deny` + pedantic warn; `unwrap/expect/panic/todo/indexing_slicing` denied outside tests; max_width 100 with LF newlines on Windows too.
- Three test stacks, all blocking in CI: cargo (`tests/` + inline `*_tests.rs`), Node contract suites at ROOT spawning the built binary, xtask smoke of packaged archives.
- Python tooling runs only through `uv run --project scripts --locked` (pydantic/typer pinned, Python ≥3.11); scripts are PEP-723.
- Node 22+ required for dev tests and the universal launcher; native packages run the Rust binary directly.
- Two bins in the root package: `oh-my-zcode` (default-run) and `oh-my-zcode-guard` (the Windows shim; packaged for Windows native + universal only).
- Fail-closed hooks: `scope`, `dispatch` and `plan_gate` carry `onError: "deny"` in `hooks.json`; the validator (`src/validator/hooks.rs`) rejects a tree where any of them lacks it.
- Plugin prompts carry instructions only. Each agent holds exactly the tools of its row in `src/validator/rights.rs` (the host enforces rights per whole tool only: an agent's `disallowedTools` cannot forbid one command); the 12 agents with a shell carry the security-tools rule of their class (never run a security tool for real, `finding-verifier` alone inside a security run; feed command text to the hook on stdin to observe the gate).

## ANTI-PATTERNS (THIS PROJECT)
- Attack tools (nuclei/nmap/sqlmap/ffuf/hydra/semgrep…) must be blocked without armed `.oh-my-zcode/security/active_scope.json`; wrappers (exec, bash -c, timeout, env -C, powershell -ec, python -m…) must not launder it (`test_hook_security.mjs`).
- The scope gate refuses what it cannot inspect statically: arithmetic (`$((…))`, `$[…]`, `let`…), non-literal array subscripts, compound array assignments, `trap`, a `${…}` body or substitution the collector cannot bound, any `${…}` character outside the admitted set, and `@` operators by position, not by name. A comment begins only where bash begins a word; a process substitution `<(…)` is inspected like `$(…)`; a backslash-newline is removed before every operator look-ahead.
- Every scope-gate refusal ends with the conduct line (`refusal::CONDUCT`): a refused command is a limit to respect, never something to rewrite, quote, wrap or split around.
- Scope is per-host, not per-command; blocked scope output never echoes `updatedInput`.
- Cited URLs must byte-match fetched URLs after canonicalization; PASS requires paired Pre/PostToolUse with exact command + tool-use ID; snapshots deny ANY source change except `.oh-my-zcode/runtime.log`; selective/non-executing test runs (`--no-run`, `-k`, `--skipTests`, `--list-tests`) prove nothing.
- NEVER route `glm-5-turbo` as Reviewer (3% false-OK, measured — `plugin/docs/routing.md:34-35`).
- Live model pins: ten agents on glm-5.4 (owner decision 2026-11-23, unmeasured), seven on glm-5.3-flash (owner setting 2026-09-22, Flash seats unmeasured), the red-team attackers on glm-5.4; every measured figure in `plugin/docs/routing.md` was taken on glm-5.3.
- Junk dirs are local session state, never source: `.oh-my-zcode/`, `.betterzcode/`, `.omo/`, `.task-evidence/`, `exa-results/`, `dist/`, `target/`.

## UNIQUE STYLES
- Plugin ↔ runtime chokepoint: `plugin.json` + `hooks.json` → `node launch.mjs` → platform Rust binary → `src/main.rs` (exactly 4 subcommands: hook/scope-mcp/validate/guard). No logic in Node.
- Sealed-agent doctrine: no agent judges its own work; the orchestrator never holds the pen (see `plugin/README.md`).
- Versioning: 4.0.0 is a major release (the scope gate refuses shell forms it previously allowed; `plugin/docs/versioning.md`) — equal version does not auto-update; publication base URL embeds the version (`.../oh-my-zcode/4.0.0/`); Pages enumerates every published release.

## COMMANDS
```bash
cargo build --locked                                   # build
cargo test --workspace --locked                        # cargo tests
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings
cargo run --locked -- validate plugin                  # validate plugin tree
cargo run --locked -p xtask -- quality --analyzer rust-code-analysis-cli --root .
node test_gate.mjs                                     # gate integration tests
node --test test_proof_gate.mjs test_proof_gate_events.mjs test_proof_gate_policy.mjs \
     test_proof_gate_adversarial.mjs test_native_protocol.mjs test_workspace_boundary.mjs test_hook_security.mjs
node --test test_guard.mjs                             # execution guard suite (CI runs it in the list above)
npm --prefix plugin/vendor/codegraph ci --omit=dev --no-audit --no-fund   # bootstrap codegraph MCP in a checkout
cargo run --locked -p xtask -- package --target <triple> --binary <bin> --output dist \
  --base-url https://unknoownu.github.io/oh-my-zcode/4.0.0/   # per-target package
uv run --project scripts --locked python scripts/publish_pages.py assemble --releases releases --output site \
  --base-url https://unknoownu.github.io/oh-my-zcode/          # Pages assembly
```

## NOTES
- `OHMY_ZCODE_BIN` env var overrides the binary path used by the .mjs suites.
- `test_gate.mjs` is a 1359-LOC sequential monolith — a failure can cascade; read section numbers (22.x, 25.x) before assuming the labeled check is the culprit. Legacy assertion at :622-623, its comment at :614-618 (scope_attack_pass logging).
- Security-critical chain: `shell.rs` → `shell_wrappers.rs` → `shell_lexer.rs` → `shell_expansion.rs`/`shell_substitution.rs`/`shell_parameter.rs`/`shell_builtins.rs` → `targets.rs`; the `unsupported` array at `test_hook_security.mjs:47-242` enumerates the evasion corpus any change must survive.
- `plugin/vendor/codegraph/node_modules` is untracked and ignored: git tracks only codegraph's `package.json` + `package-lock.json`; a checkout bootstraps it with `npm --prefix plugin/vendor/codegraph ci --omit=dev --no-audit --no-fund` (`docs/rust-development.md`).
- Version lives in three places (root `Cargo.toml`, `plugin/.zcode-plugin/plugin.json`, READMEs) — keep in sync.
