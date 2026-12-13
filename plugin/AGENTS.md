# plugin/ — ZCode plugin assets

**Generated:** 2026-09-23 by init-deep — **Refreshed:** 2026-12-13 against the 4.0.0 tree (`release/4.0.0`).

**Score:** 15 (own manifests + distinct asset domain: 48 tracked files outside `vendor/` once this one is tracked, 8 subdirs, markdown/JSON) — earned its own file.

Everything ZCode ships: manifest, hook wiring, universal launcher, 17 sealed agent prompts, 6 slash commands, 8 skills, docs. The only executable code is `bin/launch.mjs` (99 LOC Node bridge); all logic lives in the Rust binary it spawns. Agents, commands and skills carry instructions only.

## STRUCTURE
```
plugin/
├── .zcode-plugin/plugin.json  # manifest v4.0.0: agents/commands/skills dirs + 5 MCP servers
├── hooks/hooks.json           # 6 events, 9 groups, 10 handlers, all `node launch.mjs hook <handler>` (5-8s timeouts)
├── bin/launch.mjs             # picks bin/<triple>/oh-my-zcode for 5 targets; Node>=22 guard
├── agents/                    # 17 sealed prompts (builder, reviewer, verifier, explorer, vision, draft-writer, council-*, plan-*, scaffold-*, source/finding-verifier)
├── commands/                  # 6 slash commands: ohmy-council/plan/redteam/research/security/swarm
├── skills/                    # 8 SKILL.md: ai-security-carry, evidence-gate, git-master, ohmy-plan, ohmy-swarm, review-by-concern, security-gate, source-gate
├── docs/                      # the real doc tree: routing (311 LOC), ROADMAP, council, distribution, proof, versioning, scoped-execution, models/, brand/
├── vendor/codegraph/          # third-party npm package — NEVER edit; git tracks only package.json + package-lock.json, node_modules is ignored
└── README.md / README_CN.md / README_FR.md   # user-facing install guide
```

## WHERE TO LOOK
| Task | Location |
|------|----------|
| Add an agent | `agents/*.md` (sealed prompt format, 40-87 LOC each) and its row in `src/validator/rights.rs` (the agent's exact tools) |
| Add a command | `commands/ohmy-*.md` (7-178 LOC prompt files; `ohmy-plan`/`ohmy-swarm` defer to their twin skills) |
| Add a skill | `skills/<name>/SKILL.md` |
| MCP servers | `.zcode-plugin/plugin.json` mcpServers: scope (launch.mjs), semgrep, osv-scanner (external), grep.app (HTTP), vendored codegraph |
| Hook wiring | `hooks/hooks.json`: SessionStart→session_start; Pre(Bash)→scope+proof_start; Pre(Agent\|Task)→dispatch; Pre(Write\|Edit)→plan_gate; Post(Bash)→evidence; Post(web)→sources; PostToolUseFailure(Bash)→evidence_failure; UserPromptSubmit→keyword; Stop→stop. `scope`, `dispatch` and `plan_gate` set `onError: "deny"` |
| Distribution / install docs | `docs/distribution.md`, `README.md` |
| Model routing policy | `docs/routing.md`, `docs/models/frontmatter-model-pinning.md` — live pins: ten agents on glm-5.4 (owner decision 2026-11-23, unmeasured), seven on glm-5.3-flash (owner setting 2026-09-22, unmeasured), red-team attackers on glm-5.4 (`commands/ohmy-redteam.md`) |

## CONVENTIONS (differ from root)
- `src/validator` is the contract authority for this tree: after ANY change here run `cargo run --locked -- validate plugin`. It also rejects a `hooks.json` where `scope`, `dispatch` or `plan_gate` lacks `onError: "deny"`.
- Version lives in `.zcode-plugin/plugin.json` + root `Cargo.toml` + READMEs — keep in sync. 4.0.0 is a major release (the scope gate refuses shell forms it previously allowed; `docs/versioning.md`); an equal version does not auto-update, so a same-version rebuild needs a reinstall.
- Docs for plugin users live here (`plugin/docs/`), not in root `docs/` (which holds the single Rust dev guide).
- Every scope-gate refusal the model sees ends with the conduct line: a refused command is a limit to respect, never something to rewrite, quote, wrap or split around.
- `!plan` / `!swarm` at the start of a prompt load the `ohmy-plan` / `ohmy-swarm` skill (keyword hook); while a session plan is not PLAN READY, the plan gate refuses Write/Edit outside `.oh-my-zcode\`.

## ANTI-PATTERNS
- NEVER route `glm-5-turbo` as Reviewer — the only model that approves defective code (3% false-OK, measured; `docs/routing.md:34-35`).
- A scanner hit is an ALLEGATION to confirm in context, never a finding by itself (`skills/ai-security-carry/SKILL.md:17`).
- `vendor/codegraph/node_modules` (on disk after `npm --prefix plugin/vendor/codegraph ci --omit=dev --no-audit --no-fund`, never tracked) is third-party noise; never refactor or document its internals.
- `.oh-my-zcode/` inside plugin/ (evidence, plans, research) is session junk — never shipped, never source.
