---
description: Review an exact commit range with the Superpowers code-review skill
---

Review `$ARGUMENTS` as an exact `base..head` commit range. If the argument is
not a commit range, ask for the base and head before reviewing; do not infer a
range from the working tree.

1. Load the `requesting-code-review` skill and use it for the review.
2. Inspect the exact `base..head` diff.
3. Report findings in severity order: Critical, Important, Minor. Name every
   deferred finding and why.
4. Do not edit files and do not commit.
5. End with exactly one verdict line:
   `Ready to merge: Yes | With fixes | No`

A canceled review is not a passing review; record what remains unchecked.
