---
name: ai-security-carry
description: Doctrine for the security pass over AI-generated diffs. Load it when a built artifact or diff is verified, when a swarm build is closed, or when a generated change touches a trust boundary.
when_to_use: when a generated diff or artifact is verified
---

# ai-security-carry: the doctrine

> **The security pass on a generated diff is not optional, and it is not generic.**

## The carrier

The checklist below hunts what generated code carries: high-risk security vulnerabilities, unused constructs, and hardcoded debug. Nothing else.

## The rules

1. **Deterministic checks first, judgment second.** Grep/AST for each pattern below before reasoning about it; a scanner hit is an ALLEGATION to confirm in context, never a finding by itself.

2. **Unused constructs.** Imports, functions, variables, parameters added by the diff and referenced nowhere — grep the call sites, list each with its reference count.

3. **Hardcoded debug and leftover scaffolding.** Debug prints, commented-out code, test credentials, fixtures shipped in production paths, TODO comments presented as finished work.

4. **Secrets in the diff.** Keys, tokens, passwords, connection strings — one hit is critical (score 95+).

5. **Trust boundaries: validation added or REMOVED.** Compare the boundary before and after the diff: endpoints, parsers, env and file loads, deserialization. Error handling that would lose data, catches that swallow the failure, fallbacks nobody asked for — each is a finding, not a style note.

6. **Injection surfaces the diff touches.** SQL built by string concatenation, command execution, path joins on user input, template rendering, deserialization of external data. Touched = walked, named in the verdict.

7. **Auth/authz deltas state the previous behavior.** If the diff touches middleware, guards, or session handling, it says what the behavior was before — a silent change to an authorization default is a finding even when the new behavior is defensible.

8. **The verdict names the checklist.** PASS names every entry walked. Issues are CONFIRMED with file:line, the quoted line, and why it is wrong, each scored — only ≥80 reported (review-by-concern gating). "Looks fine" is not a verdict: a pass that cannot say what it checked cannot be trusted to have checked it.
