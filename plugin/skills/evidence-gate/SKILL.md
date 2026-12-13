---
name: evidence-gate
description: Doctrine of the plan-critic, builder, reviewer and verifier pipeline. Load it when a plan is written or checked, when a change must be verified, or when a role's model is chosen.
when_to_use: when a plan or a code change is verified or routed
---

# evidence-gate: the doctrine

> **An agent that writes is never an agent that judges.**

## The 15 rules

0. **The plan is checked before it is executed.** As soon as a plan, an approach or a task breakdown exists, a separate agent verifies it against the codebase: do the referenced files exist, is the step order workable, is a precondition missing, is the success criterion testable, was anything asked for dropped.
   The check is done by a SEPARATE agent, never by the plan's author, and it is grounded in the codebase: a critic that merely gives an opinion is worse than none. At most 3 rounds.

1. **Strict Builder -> Reviewer -> Verifier sequence per area**, closed loop until both signatures.

2. **Reviewer in a fresh context.** It receives the spec and the artifact, never the Builder's reasoning, so it does not repeat the Builder's errors.

3. **Commit-first verdict.** Acceptance criteria are written BEFORE looking at the code.

4. **Re-anchoring.** The specification is repeated in full at the end of the Reviewer's prompt.

5. **Verification by execution.** Reproducer that fails before and passes after; existing suite; linter; types. The signature quotes the raw outputs.

6. **Test-bias guard.** A test written afterwards that never failed proves nothing.

7. **Confidence gate.** The Builder self-scores; high confidence -> deterministic verification only, low -> full review.

8. **Multi-review aggregation** on critical areas: several independent reviews in fresh contexts, combined by **majority vote** (a finding counts if 2 reviewers out of 3 see it). **Never by union.**
   *Union would multiply false rejections; a majority vote filters out isolated alerts.*

9. **No debate between agents.** One-way flow.

10. **Structured findings**: `file:line` + severity + violated criterion. An "LGTM" without evidence is an invalid report.

11. **Agent budget**: 3 roles per area, low global ceiling. **When cutting, sacrifice a producer before a reviewer.**

12. **Mandatory metrics**: correct->incorrect flips, false-OK rate, points consumed, EIR per model.
    *Two records with different purposes. `.oh-my-zcode/evidence/<session>.jsonl` contains the hooks' execution receipts; `.oh-my-zcode/plans/<run>/report.md` is the agent's narrative. The gate reads the receipts. Compare the two: the report claims a command ran, the receipts say whether it did.*

13. **A subagent's proof cannot sign the main agent's verdict.** Whoever concludes runs the deciding command themselves, in the session that signs: ZCode hooks do not fire inside subagents, so a subagent's commands leave no receipt.
    *Delegate the work, own the verdict.*
    A deciding command needs paired pre/post events, the expected numeric exit/output, and matching artifact SHA-256/revision before execution, after execution and at signature. Later edits invalidate it. Declare assertions and ignored build artifacts before running in `.oh-my-zcode/proof-policy.json`; never relax them to obtain PASS. See `docs/proof.md`. Failed proof remains rejected on Stop retries; an honest FAIL can end the turn.

14. **Honest baseline**: compare the pipeline against "N Builders + majority vote" at equal token budget, never against a lone Builder.

## Verdict format

End every verdict with the verdict alone on the last line.
