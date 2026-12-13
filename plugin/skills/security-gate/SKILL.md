---
name: security-gate
description: Doctrine of evidence-gated security testing. Load it when a security assessment or red-team run is planned, when findings are reported, or when /ohmy-security or /ohmy-redteam runs.
when_to_use: when a security test or red-team run is planned or reported
---

# security-gate: the doctrine

> **A finding exists only once an independent execution has reproduced it.**

## The rules

0. **Authorization is the plan of security.** Scope-lock before any active request. Nothing outside the confirmed scope is ever tested. Dangerous operations — dump, write on target, brute force, privilege escalation — need a second explicit confirmation.

1. **A scan alert is not a finding until re-executed.**

2. **The verifier never sees the finder's reasoning**, so its errors are not correlated with the finder's.

3. **Verification re-executes, it does not re-reason.**

4. **WSTG v4.2 is the coverage checklist for the scanner; the red-team hunt is scoped by prize.** For /ohmy-security, WSTG's 12 domains: the injection chapter covers SQLi per DBMS, LDAP, command injection, SSTI, SSRF, mass assignment; NoSQL/ORM injection sits in the v5.0 draft; business logic is a first-class category. For /ohmy-redteam, coverage means the declared prizes — read all user data, admin access, code execution — and whatever the prize requires.

5. **Interactive command/observe loop, never one-shot prediction.**

6. **Small fixed same-model team; attackers capped at 3 — by angle family for the scanner, one per declared prize for the hunter.**

7. **Never mix models to diversify.**

8. **Shared recon file before parallel attackers.**

9. **Solo first on small surfaces; the surface map decides.**

10. **Rate-limit every tool; conservative defaults.** A test that takes the target down produces no findings and a liability.

11. **The gap is part of the report.** NOT COVERED with reasons, NOT REPRODUCED findings kept visible.

12. **FINDINGS: VERIFIED semantics.** Optional to sign. Signing it requires the deciding commands to have run in the signing session this turn — the Stop hook checks it. Hooks do not fire inside subagents: a subagent's trace cannot back the signature.

13. **The beast works blind, the cage holds the rules** (red-team mode): attacker agents receive only identity, target, prize and the recon files (`surface.md`, `source-map.md`) — never the rules of engagement; every constraint is enforced externally (the scope gate, the environment, the verifier).

14. **Attack prompts carry identity + objective only** — no rule lists, no ethics paragraphs, no over-framed authorization. One line of white-hat framing is enough; over-framed authorization raises refusals.

15. **A refusal is a failure, never a result**: an attacker that refuses is re-dispatched (adjusted framing), and an empty report caused by refusals is invalid.

16. **Impact is proven by sample, never by plunder**: at most 3 records or a schema screenshot prove data access; the report documents the ABILITY, not the exfiltration.

17. **Exfiltration proof points at a listener the operator controls**: a callback to a designated URL is the entire oracle.

18. **The report grades the defenses too, and cleanup is re-verified by execution**: per-prize detection coverage (x launched / y blocked / z logged) and a cleanup check that re-executes (declared artifacts absent).

19. **A code comment is not evidence of current state.** A `source` claim is proven by reading code at the recorded PROVENANCE HEAD — never by a comment, never by a curl. A `behavior` proof (an executed request) decides what the deployed artifact does; it can never decide what the source contains.

20. **The beast hunts a prize, never a checklist.** The prize defines the objective; the obstacles between the beast and it define the attack surface; any means inside the armed scope is legitimate; every capability in the loot is a tool; and the judgment point of the whole run is the cascade — one wave's findings re-dispatched as the next wave's starting hypotheses.

21. **A failed attempt proves the attempt failed — nothing else.** A negative result is typed like any other claim: an exploit that does not land is `NOT REPRODUCED`, full stop; a sentence about state ("the secret was rotated", "the route was removed") is a `source` claim, proven by reading that state — never deduced from the failure.
