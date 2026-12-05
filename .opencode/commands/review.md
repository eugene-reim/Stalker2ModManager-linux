---
description: Review an exact commit range with the Superpowers code-review skill
---

Review `$ARGUMENTS` as an exact `base..head` commit range. If the argument is
not a commit range, ask for the base and head before reviewing; do not infer a
range from the working tree.

This command handles the whole-branch merge gate and its
scoped follow-up reviews. Individual SDD work-package reviews
follow the pinned SDD task-reviewer and re-review contracts.

## Routing

The primary agent loads `requesting-code-review` and delegates the
independent review to `reviewer`. Supply the exact base and head,
approved scope, relevant acceptance criteria and verification evidence.
For SDD work, supply the generated review-package path.
Use the orchestrator's model routing policy.

Wait for the independent verdict. Do not review your own implementation
or substitute your own approval for the reviewer's findings.

The reviewer performs the following steps directly, without spawning
another agent:

1. Check specification compliance and implementation quality using
   the review criteria supplied by the primary agent.
2. Inspect the exact `base..head` diff.
3. Run `groma lint` when the range touches architecture-affecting files. Treat
   its “possible duplicates” as advisory: report them with evidence, do not
   block on a match alone. Prepend `$HOME/.npm-global/bin` to `PATH` if the
   binary is not found.
4. Report findings in severity order: Critical, Important, Minor. Name every
   deferred finding and why.
5. Do not edit files and do not commit. Return concise findings,
   not raw logs or full diffs.
6. End with exactly one of these three complete lines:
   `Ready to merge: Yes`
   `Ready to merge: With fixes`
   `Ready to merge: No`

These verdicts are the project gate. The review skill's own “Assessment” is
advisory and never replaces them.

The merge gate, what each verdict authorizes, deferred findings and the
canceled-review rule live in `AGENTS.md`; this command only produces the
verdict.
