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
Use the configured project model.

Wait for the independent verdict. Do not review your own implementation
or substitute your own approval for the reviewer's findings.

The reviewer performs the following steps directly, without spawning
another agent:

1. Check specification compliance and implementation quality using
   the review criteria supplied by the primary agent.
2. Inspect the exact `base..head` diff.
3. Verify architecture-related changes against the source, IPC boundaries and applicable decisions. Treat structural search results as leads, not proof.
4. Report only concrete actionable findings in severity order: Critical,
   Important, Minor, each with `file:line`, problem, why it matters and a
   suggested fix. Do not report style-only nitpicks or non-actionable
   observations as findings; omit them or list them separately as "No action
   noted". Name every deferred finding, its tracking GitHub issue or why it
   must be fixed before merge, and why.
5. Do not edit files and do not commit. Return concise findings,
   not raw logs or full diffs.
6. End with exactly one of these three complete lines:
   `Ready to merge: Yes`
   `Ready to merge: With fixes`
   `Ready to merge: No`

`Ready to merge: Yes` requires no open Critical or Important findings and
every Minor either fixed in the diff or tracked by a GitHub issue linked in
the PR before merge; otherwise return `Ready to merge: With fixes`.

These verdicts are the project gate. The review skill's own "Assessment" is
advisory and never replaces them.

The merge gate, what each verdict authorizes, deferred findings and the
canceled-review rule live in `AGENTS.md`; this command only produces the
verdict.
