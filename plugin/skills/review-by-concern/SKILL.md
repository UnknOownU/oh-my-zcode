---
name: review-by-concern
description: Doctrine for reviewing generated code one concern per pass. Load it when a diff or artifact is reviewed in the pipeline, when a review decides what to report, or when review dispatches are wired.
when_to_use: when a code review is written or dispatched
---

# review-by-concern: the doctrine

> **A review that looks at everything at once sees nothing. One concern per pass; every finding carries a confidence; only ≥80 gets reported.**

## The rules

1. **One concern per pass.** The standing concerns, each walked separately (or dispatched separately):
   - dead code & unused constructs — added by the diff, referenced nowhere (grep the call sites);
   - swallowed errors & silent fallbacks — catches that hide failures, fallbacks nobody asked for;
   - security of the diff — if `ai-security-carry` is wired to the verifier, this pass defers to it and says so;
   - tests & done-when — the tests load the shipped artifact, not a copy; the done-when is the plan's, not a paraphrase;
   - duplication — the fourth-caller rule (rule 4);
   - complexity drift — CC and SLOC reported separately, never a threshold verdict (rule 5).

2. **Rate every candidate 0-100. Report only ≥80.** 91-100 = critical bug or explicit violation of the plan; 80-90 = real, act on it; below 80 = hold it, never pad the report with it.

3. **Every finding is third-party-checkable: file, line, quoted evidence, why it matters, minimal fix.** A finding the builder could not re-derive from your message alone is an opinion, not a finding.

4. **The fourth-caller rule.** When the diff is about to add the fourth caller of the same copied block, flag the refactor — the shortest-diff instinct hands you a fifth copy instead.

5. **Complexity: report CC and SLOC separately; never a threshold verdict.** Complexity is a drift signal — a function's band moving to D-F across a diff — not an absolute sin.

6. **Do not flag** style without consequence, a threshold crossed without drift, an isolated duplicated block with no trend, or code that is merely short. Silence on a walked concern is a result — the review names every concern it walked, clean or not.
