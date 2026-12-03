import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

// Forbidden doc-surface references — the collapsed surface must not regress.
// Patterns are assembled by concatenation so the literal strings never
// appear in this file: the repo-wide test below scans tracked files,
// including this one.
const FORBIDDEN_PATTERNS = ["docs/" + "architecture", "ai-workflow" + "/", "05-" + "BACKLOG"];

// The old backlog file retires in the migration's cutover PR; its own
// historical remark mentions a retired path, so it is not a live
// reference while it still exists. Remove this exclusion when the file
// is deleted.
const RETIRED_PENDING = ["docs/" + "BACKLOG.md"];

export function findForbiddenRefs(contentByFile, patterns) {
  const violations = [];
  for (const [file, content] of contentByFile) {
    const lines = String(content).split("\n");
    lines.forEach((line, i) => {
      for (const pattern of patterns) {
        if (line.includes(pattern)) {
          violations.push({ file, line: i + 1, match: pattern });
        }
      }
    });
  }
  return violations;
}

test("matcher flags lines containing forbidden references", () => {
  const content = new Map([
    ["x.md", "see " + "docs/" + "architecture" + " for the old map"],
    ["y.md", "the " + "ai-workflow" + "/" + "guide was removed"],
    ["z.md", "renamed from " + "05-" + "BACKLOG" + ".md"],
  ]);
  const violations = findForbiddenRefs(content, FORBIDDEN_PATTERNS);
  assert.equal(violations.length, 3);
  assert.deepEqual(
    violations.map((v) => v.file),
    ["x.md", "y.md", "z.md"],
  );
  assert.equal(violations[0].line, 1);
  assert.equal(violations[0].match, "docs/" + "architecture");
});

test("matcher returns nothing for clean content", () => {
  const live = "docs/README.md and " + "docs/" + "BACKLOG" + ".md are live today";
  const content = new Map([["ok.md", live]]);
  assert.deepEqual(findForbiddenRefs(content, FORBIDDEN_PATTERNS), []);
});

test("tracked files contain no forbidden doc-surface references", () => {
  const files = execFileSync("git", ["ls-files"], { encoding: "utf8" })
    .split("\n")
    .filter(Boolean)
    .filter((f) => !RETIRED_PENDING.includes(f));
  const contentByFile = new Map(files.map((f) => [f, readFileSync(f, "utf8")]));
  const violations = findForbiddenRefs(contentByFile, FORBIDDEN_PATTERNS);
  assert.deepEqual(violations, [], `forbidden references: ${JSON.stringify(violations)}`);
});
