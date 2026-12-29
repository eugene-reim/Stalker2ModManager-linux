#!/usr/bin/env node
import { execFileSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import {
  closeSync,
  linkSync,
  mkdirSync,
  openSync,
  readFileSync,
  readdirSync,
  renameSync,
  unlinkSync,
  writeFileSync,
} from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const BRANCH_PREFIXES = ["feat", "fix", "chore", "docs", "release"];
const DEFAULT_LOCK_TIMEOUT_MS = 5000;
const LOCK_RETRY_DELAY_MS = 10;

export class CliError extends Error {
  constructor(message) {
    super(message);
    this.name = "CliError";
  }
}

class ClaimConflictError extends CliError {
  constructor(issue, owner, now) {
    super(formatOwnerConflict(issue, owner, now));
    this.name = "ClaimConflictError";
  }
}

function runCommand(command, args, cwd) {
  try {
    return execFileSync(command, args, {
      cwd,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
    });
  } catch (error) {
    const detail = error.stderr ? String(error.stderr).trim() : error.message;
    throw new Error(`${command} ${args.join(" ")} failed: ${detail}`);
  }
}

export function defaultRunGit(args, cwd) {
  return runCommand("git", args, cwd);
}

export function defaultRunGh(args, cwd) {
  return runCommand("gh", args, cwd);
}

export function resolveClaimDir({ env = process.env, cwd = process.cwd(), runGit = defaultRunGit } = {}) {
  const override = env.S2MM_CLAIM_DIR;
  if (typeof override === "string" && override.trim()) return resolve(cwd, override);
  const common = String(runGit(["rev-parse", "--git-common-dir"], cwd)).trim();
  if (!common) throw new CliError("could not resolve the git common directory; set S2MM_CLAIM_DIR");
  return join(resolve(cwd, common), "s2mm");
}

export function parseIssue(value) {
  const text = String(value ?? "").trim().replace(/^#/, "");
  if (!/^[1-9]\d*$/.test(text)) throw new CliError(`invalid issue number: ${value}`);
  return Number(text);
}

export function formatAge(ms) {
  if (!Number.isFinite(ms)) return "unknown";
  const seconds = Math.max(0, Math.floor(ms / 1000));
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}m`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h${minutes % 60 ? `${minutes % 60}m` : ""}`;
  const days = Math.floor(hours / 24);
  return `${days}d${hours % 24 ? `${hours % 24}h` : ""}`;
}

function formatOwnerConflict(issue, owner, now) {
  const age = formatAge(now - Date.parse(owner.createdAt));
  return [
    `claim conflict: issue #${issue} is already claimed by session ${owner.sessionId}`,
    `  branch: ${owner.branch ?? "unknown"}`,
    `  worktree: ${owner.worktree ?? "unknown"}`,
    `  age: ${age}`,
  ].join("\n");
}

function claimsSubdir(claimDir) {
  return join(claimDir, "claims");
}

function claimPath(claimDir, issue) {
  return join(claimsSubdir(claimDir), `${issue}.json`);
}

function serialize(claim) {
  return `${JSON.stringify(claim, null, 2)}\n`;
}

function parseClaimRaw(raw, file, issue) {
  let data;
  try {
    data = JSON.parse(raw);
  } catch (error) {
    throw new CliError(`corrupted claim file for issue #${issue} (${file}): ${error.message}`);
  }
  if (!data || typeof data !== "object" || Array.isArray(data)) {
    throw new CliError(`corrupted claim file for issue #${issue} (${file}): expected a JSON object`);
  }
  if (typeof data.sessionId !== "string" || !data.sessionId.trim()) {
    throw new CliError(`corrupted claim file for issue #${issue} (${file}): missing sessionId`);
  }
  return data;
}

function readClaimSnapshotIfExists(file, issue) {
  let raw;
  try {
    raw = readFileSync(file, "utf8");
  } catch (error) {
    if (error.code === "ENOENT") return null;
    throw new CliError(`cannot read claim file for issue #${issue} (${file}): ${error.message}`);
  }
  return { claim: parseClaimRaw(raw, file, issue), raw };
}

function readClaimIfExists(file, issue) {
  const snapshot = readClaimSnapshotIfExists(file, issue);
  return snapshot ? snapshot.claim : null;
}

function readClaim(claimDir, issue) {
  return readClaimIfExists(claimPath(claimDir, issue), issue);
}

function tempPath(file) {
  const suffix = `${process.pid}.${randomBytes(6).toString("hex")}`;
  return `${file}.${suffix}.tmp`;
}

function writeTemp(file, content) {
  const temp = tempPath(file);
  writeFileSync(temp, content, { flag: "wx" });
  return temp;
}

function writeReplaceAtomic(file, content) {
  const temp = writeTemp(file, content);
  try {
    renameSync(temp, file);
  } catch (error) {
    try {
      unlinkSync(temp);
    } catch {
      // Best effort cleanup only.
    }
    throw error;
  }
}

function writeExclusiveAtomic(file, content) {
  const temp = writeTemp(file, content);
  try {
    linkSync(temp, file);
    return true;
  } catch (error) {
    if (error.code === "EEXIST") return false;
    throw error;
  } finally {
    try {
      unlinkSync(temp);
    } catch {
      // Best effort cleanup only.
    }
  }
}

function claimLockPath(claimDir, issue) {
  return join(claimsSubdir(claimDir), `.lock-${issue}`);
}

function sleepMs(ms) {
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
}

export function resolveLockTimeoutMs(value) {
  const text = String(value ?? "").trim();
  if (!text) return DEFAULT_LOCK_TIMEOUT_MS;
  const parsed = Number(text);
  return Number.isFinite(parsed) && parsed >= 0 ? parsed : DEFAULT_LOCK_TIMEOUT_MS;
}

function acquireClaimLock(claimDir, issue, lockTimeoutMs) {
  mkdirSync(claimsSubdir(claimDir), { recursive: true });
  const file = claimLockPath(claimDir, issue);
  const deadline = Date.now() + lockTimeoutMs;
  for (;;) {
    let fd;
    try {
      fd = openSync(file, "wx");
    } catch (error) {
      if (error.code !== "EEXIST") {
        throw new CliError(`could not acquire claim lock for issue #${issue} (${file}): ${error.message}`);
      }
      const remaining = deadline - Date.now();
      if (remaining <= 0) {
        throw new CliError(
          `could not acquire claim lock for issue #${issue} within ${lockTimeoutMs}ms; another claim operation may be running or the lock is stale (${file})`,
        );
      }
      sleepMs(Math.min(LOCK_RETRY_DELAY_MS, remaining));
      continue;
    }
    try {
      writeFileSync(fd, `${process.pid}\n`);
    } catch (error) {
      try {
        closeSync(fd);
      } catch {
        // Best effort cleanup only.
      }
      try {
        unlinkSync(file);
      } catch {
        // Best effort cleanup only.
      }
      throw new CliError(`could not acquire claim lock for issue #${issue} (${file}): ${error.message}`);
    }
    closeSync(fd);
    return file;
  }
}

function releaseClaimLock(file) {
  try {
    unlinkSync(file);
  } catch (error) {
    if (error.code !== "ENOENT") {
      throw new CliError(`could not release claim lock (${file}): ${error.message}`);
    }
  }
}

function withClaimLock(claimDir, issue, lockTimeoutMs, action) {
  const lock = acquireClaimLock(claimDir, issue, lockTimeoutMs);
  try {
    return action();
  } finally {
    releaseClaimLock(lock);
  }
}

function assertClaimUnchanged(file, issue, snapshot) {
  const current = readClaimSnapshotIfExists(file, issue);
  if (!current || current.raw !== snapshot.raw) {
    throw new CliError(`claim for issue #${issue} changed concurrently; retry the operation`);
  }
  return current.claim;
}

export function claimTask({
  claimDir,
  issue,
  sessionId,
  branch,
  worktree,
  defaultWorktree = null,
  note,
  now = Date.now(),
  lockTimeoutMs = DEFAULT_LOCK_TIMEOUT_MS,
  afterRead = null,
}) {
  if (!sessionId) throw new CliError("OPENCODE_SESSION_ID is required for claim");
  const branchValue = String(branch ?? "").trim();
  if (!branchValue) throw new CliError("--branch is required for claim");
  const worktreeValue = worktree == null ? null : String(worktree).trim() || null;
  const defaultWorktreeValue = defaultWorktree == null ? null : String(defaultWorktree).trim() || null;
  return withClaimLock(claimDir, issue, lockTimeoutMs, () => {
    const file = claimPath(claimDir, issue);
    const timestamp = new Date(now).toISOString();
    for (let attempt = 0; attempt < 5; attempt++) {
      const snapshot = readClaimSnapshotIfExists(file, issue);
      if (snapshot) {
        const existing = snapshot.claim;
        if (existing.sessionId !== sessionId) throw new ClaimConflictError(issue, existing, now);
        if (afterRead) afterRead({ file, claim: existing, raw: snapshot.raw });
        assertClaimUnchanged(file, issue, snapshot);
        const updated = {
          ...existing,
          issue,
          sessionId,
          branch: branchValue,
          worktree: worktreeValue ?? existing.worktree ?? null,
          note: note ?? existing.note ?? "",
          updatedAt: timestamp,
          transfers: Array.isArray(existing.transfers) ? existing.transfers : [],
        };
        writeReplaceAtomic(file, serialize(updated));
        return { claim: updated, updated: true };
      }
      const created = {
        issue,
        sessionId,
        branch: branchValue,
        worktree: worktreeValue ?? defaultWorktreeValue ?? null,
        createdAt: timestamp,
        updatedAt: timestamp,
        note: note ?? "",
        transfers: [],
      };
      if (writeExclusiveAtomic(file, serialize(created))) return { claim: created, updated: false };
    }
    throw new CliError(`could not claim issue #${issue}: concurrent claim attempts did not settle`);
  });
}

export function releaseClaim({
  claimDir,
  issue,
  sessionId,
  force = false,
  now = Date.now(),
  lockTimeoutMs = DEFAULT_LOCK_TIMEOUT_MS,
  afterRead = null,
}) {
  return withClaimLock(claimDir, issue, lockTimeoutMs, () => {
    const file = claimPath(claimDir, issue);
    const snapshot = readClaimSnapshotIfExists(file, issue);
    if (!snapshot) throw new CliError(`no active claim for issue #${issue}`);
    const existing = snapshot.claim;
    if (!force) {
      if (!sessionId) {
        throw new CliError("OPENCODE_SESSION_ID is required to release a claim; use --force to override");
      }
      if (existing.sessionId !== sessionId) throw new ClaimConflictError(issue, existing, now);
    }
    if (afterRead) afterRead({ file, claim: existing, raw: snapshot.raw });
    assertClaimUnchanged(file, issue, snapshot);
    unlinkSync(file);
    return { claim: existing, forced: Boolean(force) };
  });
}

export function transferClaim({
  claimDir,
  issue,
  sessionId,
  to,
  now = Date.now(),
  lockTimeoutMs = DEFAULT_LOCK_TIMEOUT_MS,
  afterRead = null,
}) {
  if (!sessionId) throw new CliError("OPENCODE_SESSION_ID is required for transfer");
  const target = String(to ?? "").trim();
  if (!target) throw new CliError("--to is required for transfer");
  return withClaimLock(claimDir, issue, lockTimeoutMs, () => {
    const file = claimPath(claimDir, issue);
    const snapshot = readClaimSnapshotIfExists(file, issue);
    if (!snapshot) throw new CliError(`no active claim for issue #${issue}`);
    const existing = snapshot.claim;
    if (existing.sessionId !== sessionId) throw new ClaimConflictError(issue, existing, now);
    if (afterRead) afterRead({ file, claim: existing, raw: snapshot.raw });
    assertClaimUnchanged(file, issue, snapshot);
    const timestamp = new Date(now).toISOString();
    const transfers = Array.isArray(existing.transfers) ? [...existing.transfers] : [];
    transfers.push({ from: existing.sessionId, to: target, at: timestamp });
    const updated = {
      ...existing,
      sessionId: target,
      updatedAt: timestamp,
      transfers,
    };
    writeReplaceAtomic(file, serialize(updated));
    return { claim: updated, previous: existing };
  });
}

export function listClaims({ claimDir, now = Date.now() }) {
  let entries;
  try {
    entries = readdirSync(claimsSubdir(claimDir));
  } catch (error) {
    if (error.code === "ENOENT") return [];
    throw new CliError(`cannot read claims directory: ${error.message}`);
  }
  const claims = [];
  for (const entry of entries) {
    if (!/^\d+\.json$/.test(entry)) continue;
    const issue = Number(entry.slice(0, -".json".length));
    const claim = readClaimIfExists(join(claimsSubdir(claimDir), entry), issue);
    if (!claim) continue;
    claims.push({ ...claim, ageSeconds: ageSeconds(claim.createdAt, now) });
  }
  claims.sort((a, b) => Number(a.issue) - Number(b.issue));
  return claims;
}

function ageSeconds(createdAt, now) {
  const elapsed = now - Date.parse(createdAt);
  return Number.isFinite(elapsed) ? Math.max(0, Math.floor(elapsed / 1000)) : 0;
}

function formatClaimLine(claim, now) {
  const age = formatAge(now - Date.parse(claim.createdAt));
  const parts = [
    `issue #${claim.issue}: session ${claim.sessionId}`,
    `branch ${claim.branch ?? "unknown"}`,
    `worktree ${claim.worktree ?? "unknown"}`,
    `age: ${age}`,
  ];
  if (claim.note) parts.push(`note ${claim.note}`);
  return parts.join(", ");
}

function isIssueBranch(branch, issue) {
  const pattern = new RegExp(`^(?:${BRANCH_PREFIXES.join("|")})/${issue}(?:-|$)`);
  return pattern.test(branch);
}
function parseBranchRef(ref) {
  if (BRANCH_PREFIXES.some((prefix) => ref.startsWith(`${prefix}/`))) {
    return { branch: ref, remote: false };
  }
  const slash = ref.indexOf("/");
  if (slash > 0) {
    const rest = ref.slice(slash + 1);
    if (BRANCH_PREFIXES.some((prefix) => rest.startsWith(`${prefix}/`))) {
      return { branch: rest, remote: true };
    }
  }
  return null;
}

function worktreeMatchesIssue(worktree, issue) {
  const pattern = new RegExp(`(?:^|[/\\\\])${issue}-`);
  return pattern.test(worktree);
}

export function prReferencesIssue(pr, issue) {
  const reference = new RegExp(`(?:#|/issues/|/pull/|issues/|pull/)${issue}(?![0-9])`);
  for (const text of [pr.title, pr.body]) {
    if (typeof text === "string" && reference.test(text)) return true;
  }
  return typeof pr.headRefName === "string" && isIssueBranch(pr.headRefName, issue);
}

export function preflightTask({
  issue,
  sessionId = null,
  claimDir,
  cwd = process.cwd(),
  runGit = defaultRunGit,
  runGh = defaultRunGh,
  now = Date.now(),
}) {
  const conflicts = [];
  const warnings = [];

  try {
    const raw = runGh(["issue", "view", String(issue), "--json", "state,number,title"], cwd);
    const data = JSON.parse(raw);
    if (String(data?.state ?? "").toUpperCase() === "CLOSED") {
      conflicts.push({ type: "issue-closed", message: `issue #${issue} is closed` });
    }
  } catch (error) {
    warnings.push({ type: "gh-error", message: `could not check issue #${issue} state: ${error.message}` });
  }

  try {
    const raw = runGh(["pr", "list", "--state", "open", "--limit", "1000", "--json", "number,title,headRefName,body"], cwd);
    const prs = JSON.parse(raw);
    for (const pr of Array.isArray(prs) ? prs : []) {
      if (prReferencesIssue(pr, issue)) {
        conflicts.push({
          type: "open-pr",
          message: `open PR #${pr.number} references issue #${issue}: ${pr.title ?? ""}`.trim(),
          pr: pr.number,
        });
      }
    }
  } catch (error) {
    warnings.push({ type: "gh-error", message: `could not list open PRs: ${error.message}` });
  }

  try {
    const raw = runGit(["for-each-ref", "--format=%(refname:short)", "refs/heads", "refs/remotes"], cwd);
    const refs = String(raw)
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean);
    for (const ref of refs) {
      const parsed = parseBranchRef(ref);
      if (parsed && isIssueBranch(parsed.branch, issue)) {
        conflicts.push({
          type: "branch",
          message: `${parsed.remote ? "remote branch" : "branch"} ${ref} matches issue #${issue}`,
          branch: ref,
        });
      }
    }
  } catch (error) {
    warnings.push({ type: "git-error", message: `could not list local and remote-tracking branches: ${error.message}` });
  }

  try {
    const raw = runGit(["worktree", "list", "--porcelain"], cwd);
    const worktrees = String(raw)
      .split("\n")
      .filter((line) => line.startsWith("worktree "))
      .map((line) => line.slice("worktree ".length).trim())
      .filter(Boolean);
    for (const worktree of worktrees) {
      if (worktreeMatchesIssue(worktree, issue)) {
        conflicts.push({
          type: "worktree",
          message: `worktree ${worktree} matches issue #${issue}`,
          worktree,
        });
      }
    }
  } catch (error) {
    warnings.push({ type: "git-error", message: `could not list git worktrees: ${error.message}` });
  }

  try {
    const claim = readClaimIfExists(claimPath(claimDir, issue), issue);
    if (claim && claim.sessionId !== sessionId) {
      const age = formatAge(now - Date.parse(claim.createdAt));
      conflicts.push({
        type: "active-claim",
        message: `issue #${issue} is actively claimed by session ${claim.sessionId} (branch ${claim.branch ?? "unknown"}, worktree ${claim.worktree ?? "unknown"}, age: ${age})`,
        sessionId: claim.sessionId,
        branch: claim.branch ?? null,
        worktree: claim.worktree ?? null,
        age,
      });
    }
  } catch (error) {
    conflicts.push({ type: "claim-error", message: error.message });
  }

  return {
    issue,
    ok: conflicts.length === 0 && warnings.length === 0,
    incomplete: warnings.length > 0,
    sessionId,
    conflicts,
    warnings,
  };
}

function parseFlags(args) {
  const positional = [];
  const flags = {};
  for (let i = 0; i < args.length; i++) {
    const arg = args[i];
    if (arg === "--json" || arg === "--force") {
      flags[arg.slice(2)] = true;
    } else if (arg.startsWith("--")) {
      const name = arg.slice(2);
      if (!name) throw new CliError(`invalid flag: ${arg}`);
      const value = args[++i];
      if (value === undefined) throw new CliError(`missing value for --${name}`);
      flags[name] = value;
    } else {
      positional.push(arg);
    }
  }
  return { positional, flags };
}

function requireNoUnknownFlags(flags, allowed, command) {
  for (const name of Object.keys(flags)) {
    if (!allowed.includes(name)) throw new CliError(`unknown flag for ${command}: --${name}`);
  }
}

function emitLines(writer, text) {
  for (const line of String(text).split("\n")) writer(line);
}

export function runCli(argv, options = {}) {
  const env = options.env ?? process.env;
  const cwd = options.cwd ?? process.cwd();
  const now = typeof options.now === "function" ? options.now() : (options.now ?? Date.now());
  const writeOut = options.stdout ?? ((line) => process.stdout.write(`${line}\n`));
  const writeErr = options.stderr ?? ((line) => process.stderr.write(`${line}\n`));
  const runGit = options.runGit ?? defaultRunGit;
  const runGh = options.runGh ?? defaultRunGh;
  const sessionId = typeof env.OPENCODE_SESSION_ID === "string" ? env.OPENCODE_SESSION_ID.trim() : "";
  const lockTimeoutMs = options.lockTimeoutMs ?? resolveLockTimeoutMs(env.S2MM_CLAIM_LOCK_TIMEOUT_MS);

  try {
    const [command, ...rest] = argv;
    if (!command) {
      throw new CliError("usage: s2mm-claim.mjs <claim|status|release|transfer|preflight> ...");
    }
    const claimDir =
      command === "claim" || command === "status" || command === "release" || command === "transfer" || command === "preflight"
        ? resolveClaimDir({ env, cwd, runGit })
        : null;

    if (command === "claim") {
      const { positional, flags } = parseFlags(rest);
      requireNoUnknownFlags(flags, ["branch", "worktree", "note"], command);
      if (positional.length !== 1) throw new CliError("usage: s2mm-claim.mjs claim <issue> --branch <branch> [--worktree <path>] [--note <text>]");
      const issue = parseIssue(positional[0]);
      if (!sessionId) throw new CliError("OPENCODE_SESSION_ID is required for claim");
      const result = claimTask({
        claimDir,
        issue,
        sessionId,
        branch: flags.branch,
        worktree: flags.worktree,
        defaultWorktree: cwd,
        note: flags.note,
        now,
        lockTimeoutMs,
      });
      const verb = result.updated ? "updated" : "claimed";
      writeOut(
        `${verb} issue #${issue} for session ${result.claim.sessionId} (branch ${result.claim.branch}, worktree ${result.claim.worktree ?? "unknown"})`,
      );
      return 0;
    }

    if (command === "status") {
      const { positional, flags } = parseFlags(rest);
      requireNoUnknownFlags(flags, ["json"], command);
      if (positional.length > 1) throw new CliError("usage: s2mm-claim.mjs status [<issue>] [--json]");
      if (positional.length === 1) {
        const issue = parseIssue(positional[0]);
        const claim = readClaim(claimDir, issue);
        if (!claim) throw new CliError(`no active claim for issue #${issue}`);
        const detail = { ...claim, ageSeconds: ageSeconds(claim.createdAt, now) };
        if (flags.json) {
          writeOut(JSON.stringify(detail));
        } else {
          writeOut(formatClaimLine(detail, now));
        }
        return 0;
      }
      const claims = listClaims({ claimDir, now });
      if (flags.json) {
        writeOut(JSON.stringify(claims));
      } else if (claims.length === 0) {
        writeOut("no active claims");
      } else {
        for (const claim of claims) writeOut(formatClaimLine(claim, now));
      }
      return 0;
    }

    if (command === "release") {
      const { positional, flags } = parseFlags(rest);
      requireNoUnknownFlags(flags, ["force"], command);
      if (positional.length !== 1) throw new CliError("usage: s2mm-claim.mjs release <issue> [--force]");
      const issue = parseIssue(positional[0]);
      const force = Boolean(flags.force);
      const result = releaseClaim({ claimDir, issue, sessionId, force, now, lockTimeoutMs });
      writeOut(`released claim for issue #${issue}${result.forced ? " (forced)" : ""}`);
      return 0;
    }

    if (command === "transfer") {
      const { positional, flags } = parseFlags(rest);
      requireNoUnknownFlags(flags, ["to"], command);
      if (positional.length !== 1 || !flags.to) {
        throw new CliError("usage: s2mm-claim.mjs transfer <issue> --to <sessionId>");
      }
      const issue = parseIssue(positional[0]);
      const result = transferClaim({ claimDir, issue, sessionId, to: flags.to, now, lockTimeoutMs });
      writeOut(`transferred issue #${issue} from session ${result.previous.sessionId} to session ${result.claim.sessionId}`);
      return 0;
    }

    if (command === "preflight") {
      const { positional, flags } = parseFlags(rest);
      requireNoUnknownFlags(flags, ["json"], command);
      if (positional.length !== 1) throw new CliError("usage: s2mm-claim.mjs preflight <issue> [--json]");
      const issue = parseIssue(positional[0]);
      const report = preflightTask({
        issue,
        sessionId: sessionId || null,
        claimDir,
        cwd,
        runGit,
        runGh,
        now,
      });
      if (flags.json) {
        writeOut(JSON.stringify(report));
      } else if (report.ok) {
        writeOut(`preflight ok: issue #${issue} has no conflicts`);
      } else if (report.conflicts.length > 0) {
        writeOut(`preflight conflicts for issue #${issue}:`);
        for (const conflict of report.conflicts) writeOut(`  - [${conflict.type}] ${conflict.message}`);
        if (report.warnings.length > 0) {
          writeOut(`preflight incomplete: ${report.warnings.length} check(s) failed`);
        }
      } else {
        writeOut(`preflight incomplete for issue #${issue}: checks could not complete`);
      }
      for (const warning of report.warnings) writeErr(`warning: ${warning.message}`);
      return report.ok ? 0 : 1;
    }

    throw new CliError(`unknown command: ${command}`);
  } catch (error) {
    if (error instanceof CliError) {
      emitLines(writeErr, error.message);
      return 1;
    }
    emitLines(writeErr, error.message ?? String(error));
    return 1;
  }
}

const isMain = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  process.exitCode = runCli(process.argv.slice(2));
}
