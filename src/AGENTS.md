# src/ — Rust runtime crate

**Generated:** 2026-09-23 by init-deep — **Refreshed:** 2026-12-13 against the 4.0.0 tree (`release/4.0.0`).

**Score:** 28 (file count, code ratio, module boundary, symbol density, reference centrality all high) — earned its own file.

Workspace root package: lib `oh_my_zcode` + bins `oh-my-zcode` and `oh-my-zcode-guard`. Implements the five hook gates (proof, sources, security/scope, plan, stop) and the keyword hook, the scope MCP server, the plugin validator, and the Windows execution-level guard.

## STRUCTURE
```
src/
├── main.rs           # clap CLI: hook <event> | scope-mcp | validate [path] | guard <action>; stdin capped 8 MiB
├── guard_shim.rs     # second bin `oh-my-zcode-guard`: Windows shim, links no plugin library, delegates to `guard`
├── lib.rs            # public API: declares guard, hook, mcp, proof, scope, validator, workspace (+ windows_metadata, feature-gated)
├── workspace.rs      # workspace root resolution (.oh-my-zcode/.git/Cargo.toml markers), read/evidence roots, session keys
├── hook.rs + hook/   # table dispatch (`HANDLERS`) for the 10 handlers hooks.json registers
├── guard.rs + guard/ # execution-level guard: twelve guarded names, install/uninstall/status (Windows), portable exec rule
├── proof.rs + proof/ # evidence gate: receipts, snapshots, policy, evaluation
├── scope.rs + scope/ # scope model: ValidatedScope, read_scope, host/target rules
├── mcp.rs + mcp/     # stdio JSON-RPC scope server (MAX_FRAME_BYTES cap)
└── validator.rs + validator/  # plugin tree/archive validation
```

## WHERE TO LOOK
| Task | Location |
|------|----------|
| Add/change a hook event | `hook.rs` `HANDLERS` table + `hook/events.rs` parsers; wire in `plugin/hooks/hooks.json` too, and in `validator/hooks.rs` (topology + `FAIL_CLOSED`) |
| Scope / attack-command blocking | `hook/security.rs` → `hook/targets.rs` → `hook/shell.rs` |
| Shell parsing / wrapper evasion | `hook/shell.rs` + `hook/shell_lexer.rs` (18-method state machine), `hook/shell_wrappers.rs`; `hook/shell_expansion.rs` (collectors for `${…}`, backticks, `$(…)`, `$((…))`/`$[…]`; arithmetic and literal-subscript checks; the brace rule; backslash-newline removal), `hook/shell_substitution.rs` (walk of a `$(…)` or `<(…)` body; refuses what the collector may end early), `hook/shell_parameter.rs` (`${…}` body: admitted character set, `@` by position), `hook/shell_builtins.rs` (`let`, declaration family, `printf -v`, `read`, `test -v`, `unset`: arithmetic, subscripts, compound array assignments) |
| Refusal text of the scope gate | `hook/refusal.rs` (`CONDUCT` line last, whole message within the host's 500 UTF-16 units) |
| Plan gate / keyword hook | `hook/plan_gate.rs` (Write\|Edit outside `.oh-my-zcode\` refused while a session plan is not PLAN READY), `hook/keyword.rs` (`!plan`/`!swarm` → twin skill) |
| Execution guard | `guard.rs` (`run_*` entries), `guard/names.rs` (`GUARDED_NAMES`), `guard/rule.rs` (`run_exec`), `guard/install.rs`/`uninstall.rs`/`status.rs`/`path_edit.rs`/`record.rs`, `guard/state.rs` (marker + session-start notice: guard absent or out of date, or a shim missing, altered or unreadable); shim `guard_shim.rs` |
| Agent rights | `validator/rights.rs` (`RIGHTS`: one row of `tools` + `disallowedTools` per agent, checked for every agent) |
| Proof receipts & PASS verdicts | `proof/records.rs`, `proof/evaluation.rs`, `proof/policy.rs` |
| Source/artifact fingerprints | `proof/snapshot.rs`, `proof/snapshot_entries.rs`, `proof/snapshot_selection.rs` |
| Citation tracking | `hook/sources.rs`, `hook/source_identity.rs` |
| Stop gate | `hook/stop.rs` |
| MCP scope server | `mcp/wire.rs`, `mcp/catalog.rs`, `mcp/dispatch.rs` |
| Plugin validation | `validator/*.rs` (manifest, agents, hooks, marketplace, routing, runtime, content, files) |
| Session-start update notice | `hook/update.rs`; audit log `hook/audit.rs` |

## KEY SYMBOLS (refs across src/xtask/tests, `rg --type rust` lines, re-measured 2026-12-13)
`ProofError` (63), `HookError` (54), `validator::validate` (55), `proof::{Claim, Policy}` (46), `workspace::*` helpers (44), `proof::evaluate` (36), `ProofContext` (20), `ValidatedScope` (20), `read_scope` (15), `GUARDED_NAMES` (14), `hook::run` (11) — sole hook entry; `refusal::CONDUCT` (7), `shell::analyze` (4), `mcp::run` (2).

## CONVENTIONS (differ from root)
- Flat mod file + submodule dir: `src/hook.rs` + `src/hook/*.rs` — NEVER `mod.rs`.
- Submodules are `pub(super)` (169 items); only module roots (`hook.rs`, `proof.rs`, …) export publicly via `lib.rs`.
- Unit tests live inline as `*_tests.rs` siblings (`mcp/frame_tests.rs`, `scope/host_tests.rs`, `scope/target_tests.rs`, `validator/files_tests.rs`); heavier integration tests go to root `tests/`.
- Denied everywhere outside tests: `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`, `unreachable`, `indexing_slicing`. Cognitive complexity 15, 50-line fn, 4-arg max (clippy.toml).
- Hooks that must fail closed (`scope`, `dispatch`, `plan_gate`) are listed in `validator/hooks.rs` `FAIL_CLOSED`; a new blocking handler joins that list and sets `onError: "deny"`.

## ANTI-PATTERNS
- A `shell_lexer.rs` misparse is a gate bypass: any change must survive the evasion corpus in `test_hook_security.mjs:47-242` (exec, bash -c, timeout, env -C, powershell -ec, brace expansion, quote-splitting hosts).
- What the shell modules cannot bound statically is refused, never guessed: arithmetic, non-literal subscripts, compound array assignments, `trap`, unbounded `${…}` bodies and substitutions, characters outside the admitted set. A comment begins only where bash begins a word; `<(…)` is walked like `$(…)`.
- Every scope-gate refusal goes through `refusal::text` so it ends with `CONDUCT`; never build a refusal string by hand.
- `proof/snapshot_entries.rs` is tamper-evidence core: source modify/add/delete/restore-bytes/mtime-only, during OR after execution, must all deny; only `.oh-my-zcode/runtime.log` changes are exempt.
- PASS never rests on a nonzero exit or unpaired Pre/PostToolUse events — full pairing invariants live in `test_proof_gate.mjs`.
