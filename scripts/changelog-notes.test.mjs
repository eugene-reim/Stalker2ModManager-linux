import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { extractSection, extractSectionFromFile } from "./changelog-notes.mjs";

const fixture = `# Changelog

All notable changes.

## [0.3.0] — 2026-12-01

### Added

- Newer entry.

## [0.2.0] — 2026-11-29

### Fixed

- Older entry.
`;

const fixtureNotes = `## [0.2.0] — 2026-11-29

### Fixed

- Older entry.
`;

test("extracts only the requested version section", () => {
  const dir = mkdtempSync(join(tmpdir(), "s2mm-notes-test-"));
  try {
    const changelog = join(dir, "CHANGELOG.md");
    writeFileSync(changelog, fixture);

    assert.equal(extractSectionFromFile(changelog, "0.2.0"), fixtureNotes);
    assert.equal(extractSection(fixture, "v0.2.0"), fixtureNotes);
    assert.doesNotMatch(extractSection(fixture, "0.3.0"), /Older entry/);
  } finally {
    rmSync(dir, { recursive: true });
  }
});

test("fails when the requested version is missing", () => {
  assert.throws(() => extractSection(fixture, "9.9.9"), /no section for 9\.9\.9/);
});

test("writes notes to a file and exits non-zero when the section is missing", () => {
  const dir = mkdtempSync(join(tmpdir(), "s2mm-notes-cli-test-"));
  const script = join(import.meta.dirname, "changelog-notes.mjs");
  try {
    const changelog = join(dir, "CHANGELOG.md");
    const output = join(dir, "notes", "release-notes.md");
    writeFileSync(changelog, fixture);

    const ok = spawnSync(process.execPath, [script, "0.2.0", output, "--changelog", changelog], { encoding: "utf8" });
    assert.equal(ok.status, 0, ok.stderr);
    assert.equal(readFileSync(output, "utf8"), fixtureNotes);

    const missingOutput = join(dir, "missing.md");
    const missing = spawnSync(process.execPath, [script, "9.9.9", missingOutput, "--changelog", changelog], {
      encoding: "utf8",
    });
    assert.equal(missing.status, 1);
    assert.match(missing.stderr, /no section for 9\.9\.9/);
    assert.equal(existsSync(missingOutput), false);
  } finally {
    rmSync(dir, { recursive: true });
  }
});

test("--check succeeds without writing a file", () => {
  const dir = mkdtempSync(join(tmpdir(), "s2mm-notes-check-test-"));
  const script = join(import.meta.dirname, "changelog-notes.mjs");
  try {
    const changelog = join(dir, "CHANGELOG.md");
    writeFileSync(changelog, fixture);

    const result = spawnSync(process.execPath, [script, "--check", "0.2.0", "--changelog", changelog], {
      encoding: "utf8",
    });
    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stdout, /release notes for 0\.2\.0 are present/);
    assert.deepEqual(readdirSync(dir), ["CHANGELOG.md"]);
  } finally {
    rmSync(dir, { recursive: true });
  }
});

test("--check exits 1 for a missing section without writing a file", () => {
  const dir = mkdtempSync(join(tmpdir(), "s2mm-notes-check-missing-test-"));
  const script = join(import.meta.dirname, "changelog-notes.mjs");
  try {
    const changelog = join(dir, "CHANGELOG.md");
    writeFileSync(changelog, fixture);

    const result = spawnSync(process.execPath, [script, "--check", "9.9.9", "--changelog", changelog], {
      encoding: "utf8",
    });
    assert.equal(result.status, 1);
    assert.match(result.stderr, /no section for 9\.9\.9/);
    assert.deepEqual(readdirSync(dir), ["CHANGELOG.md"]);
  } finally {
    rmSync(dir, { recursive: true });
  }
});

test("--check exits 1 for a duplicate section", () => {
  const dir = mkdtempSync(join(tmpdir(), "s2mm-notes-check-duplicate-test-"));
  const script = join(import.meta.dirname, "changelog-notes.mjs");
  try {
    const changelog = join(dir, "CHANGELOG.md");
    writeFileSync(
      changelog,
      `# Changelog

## [0.2.0] — 2026-11-29

- First copy.

## [0.2.0] — 2026-11-30

- Second copy.
`,
    );

    const result = spawnSync(process.execPath, [script, "--check", "0.2.0", "--changelog", changelog], {
      encoding: "utf8",
    });
    assert.equal(result.status, 1);
    assert.match(result.stderr, /2 sections for 0\.2\.0/);
    assert.deepEqual(readdirSync(dir), ["CHANGELOG.md"]);
  } finally {
    rmSync(dir, { recursive: true });
  }
});
