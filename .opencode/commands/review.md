---
description: Review an exact commit range with the Superpowers code-review skill
---

Review `$ARGUMENTS` as an exact `base..head` commit range. If the argument is
not a commit range, ask for the base and head before reviewing; do not infer a
range from the working tree.

1. Load the `requesting-code-review` skill and use it for the review.
2. Inspect the exact `base..head` diff.
3. Run `groma lint` when the range touches architecture-affecting files. Treat
   its “possible duplicates” as advisory: report them with evidence, do not
   block on a match alone. Prepend `$HOME/.npm-global/bin` to `PATH` if the
   binary is not found.
4. Report findings in severity order: Critical, Important, Minor. Name every
   deferred finding and why.
5. Do not edit files and do not commit.
6. End with exactly one of these three complete lines:
   `Ready to merge: Yes`
   `Ready to merge: With fixes`
   `Ready to merge: No`

These verdicts are the project gate. The review skill's own “Assessment:
Ready to proceed” is advisory and never replaces them.

Only `Ready to merge: Yes` authorizes a merge. `Ready to merge: With fixes`
requires a scoped re-review of the fix commit and a new verdict before any
merge; `No` blocks the merge.

A canceled review is not a passing review; record what remains unchecked.
