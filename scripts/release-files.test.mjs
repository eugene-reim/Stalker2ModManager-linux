import assert from "node:assert/strict";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { test } from "node:test";
import { findBundle, releaseTargets } from "./release-files.mjs";

test("release packaging selects the requested version rather than a stale bundle", () => {
  const dir = mkdtempSync(join(tmpdir(), "s2mm-release-test-"));
  try {
    for (const name of ["S2MM_0.1.0_amd64.deb", "S2MM_0.1.1_amd64.deb", "S2MM_0.1.10_amd64.deb"]) writeFileSync(join(dir, name), "test");
    assert.equal(basename(findBundle(dir, "0.1.1", ".deb")), "S2MM_0.1.1_amd64.deb");
    assert.throws(() => findBundle(dir, "0.2.0", ".deb"), /0\.2\.0/);
  } finally {
    assert.equal(dirname(dir), tmpdir());
    assert.ok(basename(dir).startsWith("s2mm-release-test-"));
    rmSync(dir, { recursive: true });
  }
});

test("release packaging selects AppImage bundles", () => {
  const dir = mkdtempSync(join(tmpdir(), "s2mm-release-test-"));
  try {
    for (const name of ["S2MM_0.1.2_amd64.AppImage", "S2MM_0.2.0_amd64.AppImage"]) writeFileSync(join(dir, name), "test");
    assert.equal(basename(findBundle(dir, "0.2.0", ".AppImage")), "S2MM_0.2.0_amd64.AppImage");
    assert.throws(() => findBundle(dir, "0.3.0", ".AppImage"), /0\.3\.0/);
  } finally {
    rmSync(dir, { recursive: true });
  }
});

test("release packaging selects RPM bundles by version", () => {
  const dir = mkdtempSync(join(tmpdir(), "s2mm-release-test-"));
  try {
    for (const name of ["S2MM-0.1.1-1.x86_64.rpm", "S2MM-0.1.10-1.x86_64.rpm"]) writeFileSync(join(dir, name), "test");
    assert.equal(basename(findBundle(dir, "0.1.1", ".rpm")), "S2MM-0.1.1-1.x86_64.rpm");
    assert.equal(basename(findBundle(dir, "0.1.10", ".rpm")), "S2MM-0.1.10-1.x86_64.rpm");
    assert.throws(() => findBundle(dir, "0.2.0", ".rpm"), /0\.2\.0/);
  } finally {
    rmSync(dir, { recursive: true });
  }
});

test("release packaging picks RPM on Fedora and deb elsewhere", () => {
  assert.deepEqual(releaseTargets("fedora"), ["rpm", "appimage"]);
  assert.deepEqual(releaseTargets("ubuntu"), ["deb", "appimage"]);
});
