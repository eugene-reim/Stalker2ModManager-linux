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
Use the configured project model. Before requesting the final merge gate
with deferred findings, the primary supplies each tracking GitHub issue URL
and the PR link as evidence; the reviewer verifies them read-only and reports
missing verification instead of assuming success.

Wait for the independent verdict. Do not review your own implementation
or substitute your own approval for the reviewer's findings.

The reviewer performs the following steps directly, without spawning
another agent:

1. Check specification compliance and implementation quality using
   the review criteria supplied by the primary agent.
2. Inspect the exact `base..head` diff.
3. Verify architecture-related changes against the source, IPC boundaries and applicable decisions. Treat structural search results as leads, not proof.
4. Be strict and report all concrete findings in severity order: Critical,
   Important, Minor, each with `file:line`, what is wrong, why it matters and
   the required fix. Report Minor style, documentation, maintainability and
   test-quality concerns as findings; do not omit a finding because it seems
   minor or stylistic. A finding is any concrete concern in the reviewed
   range. Every finding must receive a disposition: fixed in the change, or
   deferred via a GitHub issue naming the source review/range, `file:line`
   and reason, linked in the PR; a deferred finding is a finding tracked
   instead of fixed, and supplied tracking links are verified read-only. A
   no-action record is only for a true scope fact that cannot be changed in
   the change (for example a historical record or required public visibility),
   recorded with the reason in the PR and subject to reviewer/maintainer
   challenge; it is not a way to dismiss style, documentation, maintainability,
   test-quality or minor quality findings. No finding may live only in PR text
   or chat.
5. Do not edit files and do not commit. Return concise findings,
   not raw logs or full diffs.
6. End with exactly one of these three complete lines:
   `Ready to merge: Yes`
   `Ready to merge: With fixes`
   `Ready to merge: No`

`Ready to merge: Yes` requires no open Critical or Important findings and
every Minor either fixed in the diff or deferred via a GitHub issue linked in
the PR; any finding without a fixed or tracked disposition blocks `Yes`.
Return `Ready to merge: With fixes` for findings that can be resolved in a
revision (open Critical or Important findings, or unfixed or untracked Minor
findings, including unverified tracking links). Return `Ready to merge: No`
for blocking or unfixable findings.

These verdicts are the project gate. The review skill's own "Assessment" is
advisory and never replaces them.

The merge gate, what each verdict authorizes, deferred findings and the
canceled-review rule live in `AGENTS.md`; this command only produces the
verdict.
