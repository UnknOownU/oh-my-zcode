---
name: source-gate
description: Doctrine of evidence-gated research. Load it when a question is researched against external sources, when a citing report is written or reviewed, or when a claim is checked against its source.
when_to_use: when research claims or citations are checked
---

# source-gate: the doctrine

> **A source you have not opened is not a source.**

## The 12 rules

1. **A fetched page is a source. A search result is not.**
   A search returns a snippet selected to match the query, so a claim resting on one is a claim about the snippet, not about the document.

2. **Read the full text, not the abstract.** Much of what a citation gets wrong is invisible from the abstract.

3. **Confront claim by claim, never globally.** For each claim, quote verbatim the passage that carries it. No quote, no claim.

4. **Repair, do not delete.** For an unsupported claim, write the strongest statement the source actually licenses.

5. **Scope drift, not invention, is the dominant defect.** A figure averaged over one model family, reported without that qualifier, is the error that survives review: the number is real, the claim is not. Check numbers digit by digit and scopes word by word.

6. **Whoever publishes opens the sources.** A subagent's fetches are invisible to the runtime that signs.
   *Same mechanism as rule 13 of the code pipeline: ZCode hooks do not fire inside subagents.*

7. **Decompose once, then go deep.** At most three axes, and no second layer.

8. **Stop on a signal, not on a counter.** An axis is done when the last two sources opened produced no claim that was not already in the notes.

9. **A refutation travels immediately. A positive claim waits for its source.**
   *A false refutation costs one abandoned path, a false premise costs the whole report.*

10. **Agent ceiling: three, and expect less.**

11. **Do not try to buy diversity on this platform.** Running "different models" gives you the same model under several names, and correlated errors are exactly what a second reader is supposed to remove. Rule 10 therefore binds harder here.

12. **The gap is part of the answer.** A report with no stated gap claims a completeness nobody has measured.

## The gate

The `Stop` hook enforces rules 1 and 6 mechanically. A turn ending on `SOURCES: VERIFIED` is refused when a cited URL was never retrieved in that session.

- Only a retrieval counts, and it is recognised by its **input shape** — anything carrying a `url`. ZCode's `WebFetch` and Z.AI's `webReader` MCP tool both qualify; `WebSearch` and `webSearchPrime` are logged and never counted as reading.
- **A failed retrieval is not a retrieval.** A 403 is recorded as `fetch_failed`, and citing it is refused.
- **The gate refuses what the log contradicts, never what it is silent about.** Citing an unfetched page is a contradiction. Signing without citing anything, in a session that did fetch pages, is a silence — the citations are in the report file, and the hook only sees the message. Signing when the session retrieved nothing at all is a contradiction again, and stays blocked.
- The window is the **session**, not the turn — unlike the evidence gate. A verdict speaks about the current state of the code, so its proof must be fresh; a paper fetched twenty minutes ago still says what it said.
- The signature is optional and the gate is silent without it. Signing it without having opened the sources is what gets refused.

## Reading

Keep fetched pages in context in full rather than summarising them at every hop: a summary of a source is one more layer between the claim and the text.
