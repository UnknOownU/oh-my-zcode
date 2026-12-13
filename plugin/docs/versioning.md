# Versioning — the policy

> **Current source version: 4.0.1.** 4.0.1 is a patch release by the table below: subagents no longer leave work running after their report, and one source note is corrected; what 4.0.0 changed is listed in [its release notes](https://github.com/UnknOownU/oh-my-zcode/releases/tag/v4.0.0). Two changes land together: (1) **Background work.** ZCode runs a subagent in the background by default, and since ZCode 4.1.2 a background subagent that reports while work it started in the background (a shell command, a workflow) is still running stays alive: its task is marked `parked`, the orchestrating session receives an intermediate notification, and the subagent starts a new turn by itself when that work ends. This is read in ZCode's design document for 4.2.0 (`apps/zcode-cli/docs/design/v2/tool/07-subagent.md`), not measured in a live run. The twelve agents with a shell now stop every process they started in the background before they report, and the six orchestrations (the `ohmy-plan` and `ohmy-swarm` skills, `/ohmy-research`, `/ohmy-security`, `/ohmy-council`, `/ohmy-redteam`) no longer take a `parked` notification for a report: they ask the role to stop that work and report — red-team attackers are left to finish — and wait for the task to complete. (2) **Source note.** Limit L9 of [scoped execution](scoped-execution.md) said it was read in the ZCode 4.0.0 host bundle; the bundle read was that of ZCode 4.2.0, and the same facts hold in the 4.0.0 source. Build evidence records the source commit and archive checksums. The [published marketplace](https://unknoownu.github.io/oh-my-zcode/marketplace.json) is live and identifies the available universal package. All live native and universal marketplaces are named `unknoownu`; the stable native aliases and how versioned release URLs work are documented in [distribution and installation](distribution.md).

---

## Semver, for this plugin

| Bump | Means |
|---|---|
| **major** | new era or breaking behavior (a gate starts blocking something it allowed, or a contract changes) |
| **minor** | new command / agent / gate / skill |
| **patch** | fixes, diagnostics, docs releases |

## Release rules

1. **Never downgrade.** ZCode compares the marketplace version against `plugin.json` (semver sorting) to offer updates — a version below an installed one would never be offered, stranding existing installs. Official docs, verified 2026-08-19.
2. **Keep versions consistent.** Both workspace Cargo manifests, `plugin.json`, and the generated marketplaces must agree. The owner requested that this installation repair replace the 3.0.0 distributions without a version bump. Existing 3.0.0 installations therefore require a clean reinstall; equal versions do not produce an update notice. Future changes follow the semver policy above.
3. **Bind release evidence to the archive.** Packaging records the target platform and the SHA-256 of the release archive. Tests and release checks must identify the binary and package they actually exercised.
4. **Validation is read-only.** `oh-my-zcode validate` checks source declarations; `--packaged` additionally requires the runtime files for the declared package form. It never writes a mutable content stamp or rewrites versions.
5. **No compatibility layer.** Version 3 uses its current native commands and state contracts. Obsolete runtime paths are removed instead of retained through fallbacks or migrations.

## GitHub tags

- Format: `vMAJOR.MINOR.PATCH` (`v1.9.2`, not `1.9.2`).
- One tag per shipped version. For the corrected 3.0.0 assets, `oh-my-zcode-3.0.0-build.json` in the release records their exact source commit, workflow run and ZIP checksums. Use that commit to reproduce the correction; the original tag is not rewritten.
- Note: versions absent from the local cache (**1.3.0**, **1.9.0**) have no tag in the repo history — they were never replayed, and the history is not renumbered.
