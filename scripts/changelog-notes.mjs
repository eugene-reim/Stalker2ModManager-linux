#!/usr/bin/env node
// Extracts one version's section from CHANGELOG.md for release notes.
//   node scripts/changelog-notes.mjs <version> <output.md> [--changelog <file>]
//   node scripts/changelog-notes.mjs --check <version> [--changelog <file>]
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(import.meta.dirname, "..");
const versionPattern = /^v?\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/;

// Matches "## [0.2.0] — 2026-11-29" (also accepts an en dash or hyphen).
const sectionHeading = /^##\s+\[([^\]]+)\]\s*(?:[—–-]\s*)?.*$/;

export function extractSection(markdown, version) {
  const wanted = version.replace(/^v/, "");
  const lines = markdown.split(/\r?\n/);
  const starts = [];

  for (let index = 0; index < lines.length; index += 1) {
    const match = sectionHeading.exec(lines[index]);
    if (match?.[1] === wanted) starts.push(index);
  }

  if (starts.length === 0) throw new Error(`CHANGELOG.md has no section for ${wanted}`);
  if (starts.length > 1) throw new Error(`CHANGELOG.md has ${starts.length} sections for ${wanted}`);

  const start = starts[0];
  let end = lines.length;
  for (let index = start + 1; index < lines.length; index += 1) {
    if (/^##\s+/.test(lines[index])) {
      end = index;
      break;
    }
  }

  return `${lines.slice(start, end).join("\n").trimEnd()}\n`;
}

export function extractSectionFromFile(changelogPath, version) {
  return extractSection(readFileSync(changelogPath, "utf8"), version);
}

function usage() {
  console.error("usage: node scripts/changelog-notes.mjs <version> <output.md> [--changelog <file>]");
  console.error("       node scripts/changelog-notes.mjs --check <version> [--changelog <file>]");
}

function main(argv) {
  const checkOnly = argv.includes("--check");
  const args = argv.filter((arg) => arg !== "--check");
  const changelogFlag = args.indexOf("--changelog");
  const hasChangelogFlag = changelogFlag !== -1;
  let changelogPath = join(root, "CHANGELOG.md");
  if (hasChangelogFlag) {
    changelogPath = args[changelogFlag + 1];
    args.splice(changelogFlag, 2);
  }

  const [version, outputPath] = args;
  const arityOk = checkOnly ? args.length === 1 : args.length === 2;
  if (!version || !arityOk || (hasChangelogFlag && !changelogPath)) {
    usage();
    process.exit(1);
  }
  if (!versionPattern.test(version)) {
    console.error(`invalid version: ${version}`);
    process.exit(1);
  }

  try {
    const notes = extractSectionFromFile(changelogPath, version);
    const normalized = version.replace(/^v/, "");
    if (checkOnly) {
      console.log(`release notes for ${normalized} are present`);
      return;
    }
    mkdirSync(dirname(resolve(outputPath)), { recursive: true });
    writeFileSync(outputPath, notes);
    console.log(`wrote release notes for ${normalized} to ${outputPath}`);
  } catch (error) {
    console.error(error.message);
    process.exit(1);
  }
}

const invokedDirectly = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (invokedDirectly) main(process.argv.slice(2));
