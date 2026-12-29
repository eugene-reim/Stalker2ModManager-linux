import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { claimTask, releaseClaim, resolveClaimDir, resolveLockTimeoutMs, runCli } from "./s2mm-claim.mjs";

const SCRIPT = fileURLToPath(new URL("./s2mm-claim.mjs", import.meta.url));

function makeStore() {
  const root = mkdtempSync(join(tmpdir(), "s2mm-claim-test-"));
  return {
    root,
    claimDir: join(root, "store"),
    cleanup() {
      rmSync(root, { recursive: true, force: true });
    },
  };
}

function buildEnv(store, sessionId, extraEnv = {}) {
  const env = { ...process.env, S2MM_CLAIM_DIR: store.claimDir, ...extraEnv };
  if (!sessionId) delete env.OPENCODE_SESSION_ID;
  else env.OPENCODE_SESSION_ID = sessionId;
  return env;
}

function runCliProcess(store, args, { sessionId, cwd = store.root, extraEnv } = {}) {
  return spawnSync(process.execPath, [SCRIPT, ...args], {
    env: buildEnv(store, sessionId, extraEnv),
    cwd,
    encoding: "utf8",
  });
}

function spawnCliProcess(store, args, { sessionId } = {}) {
  return new Promise((resolvePromise) => {
    const child = spawn(process.execPath, [SCRIPT, ...args], {
      env: buildEnv(store, sessionId),
      cwd: store.root,
    });
    let stdout = "";
    let stderr = "";
    child.stdout.setEncoding("utf8");
    child.stderr.setEncoding("utf8");
    child.stdout.on("data", (chunk) => {
      stdout += chunk;
    });
    child.stderr.on("data", (chunk) => {
      stderr += chunk;
    });
    child.on("close", (status) => resolvePromise({ status, stdout, stderr }));
  });
}

const output = (result) => `${result.stdout}${result.stderr}`;
const claimFile = (store, issue) => join(store.claimDir, "claims", `${issue}.json`);
const lockFile = (store, issue) => join(store.claimDir, "claims", `.lock-${issue}`);
const readClaim = (store, issue) => JSON.parse(readFileSync(claimFile(store, issue), "utf8"));
const replacementClaim = (issue, sessionId) => ({
  issue,
  sessionId,
  branch: `feat/${issue}-${sessionId}`,
  worktree: `/work/${issue}-${sessionId}`,
  createdAt: "2026-12-29T00:00:00.000Z",
  updatedAt: "2026-12-29T00:00:00.000Z",
  note: "",
  transfers: [],
});

function makePreflightOptions(
  store,
  {
    sessionId = "sess-a",
    issueState = "OPEN",
    prs = [],
    branches = [],
    remoteBranches = [],
    worktrees = [],
    failGit = null,
    failGh = null,
    now = Date.now(),
  } = {},
) {
  const gitCalls = [];
  const ghCalls = [];
  const runGit = (args) => {
    gitCalls.push(args);
    if (failGit && args[0] === failGit) throw new Error(`git ${failGit} failed (fixture)`);
    if (args[0] === "for-each-ref") {
      const refs = [...branches, ...remoteBranches];
      return refs.length ? `${refs.join("\n")}\n` : "";
    }
    if (args[0] === "worktree" && args[1] === "list") {
      return worktrees.map((worktree) => `worktree ${worktree}\nHEAD 0000000\nbranch refs/heads/main\n`).join("\n");
    }
    throw new Error(`unexpected git call: ${args.join(" ")}`);
  };
  const runGh = (args) => {
    ghCalls.push(args);
    if (failGh && args[0] === failGh) throw new Error(`gh ${failGh} failed (fixture)`);
    if (args[0] === "issue" && args[1] === "view") {
      return JSON.stringify({ number: Number(args[2]), state: issueState, title: "issue" });
    }
    if (args[0] === "pr" && args[1] === "list") return JSON.stringify(prs);
    throw new Error(`unexpected gh call: ${args.join(" ")}`);
  };
  return { env: buildEnv(store, sessionId), cwd: store.root, runGit, runGh, now, gitCalls, ghCalls };
}

function runCoreCli(args, options) {
  const stdout = [];
  const stderr = [];
  const status = runCli(args, {
    env: options.env,
    cwd: options.cwd,
    runGit: options.runGit,
    runGh: options.runGh,
    now: options.now,
    stdout: (line) => stdout.push(line),
    stderr: (line) => stderr.push(line),
  });
  return { status, stdout: stdout.join("\n"), stderr: stderr.join("\n"), output: [...stdout, ...stderr].join("\n") };
}

test("missing OPENCODE_SESSION_ID rejects claim without creating a file", () => {
  const store = makeStore();
  try {
    const result = runCliProcess(store, ["claim", "153", "--branch", "feat/153-task-claims"]);
    assert.equal(result.status, 1);
    assert.match(output(result), /OPENCODE_SESSION_ID/);
    assert.equal(existsSync(claimFile(store, 153)), false);
  } finally {
    store.cleanup();
  }
});

test("claim succeeds for first session and rejects another session with owner details", () => {
  const store = makeStore();
  try {
    const first = runCliProcess(
      store,
      ["claim", "153", "--branch", "feat/153-task-claims", "--worktree", "/work/wt-153", "--note", "owner note"],
      { sessionId: "sess-a" },
    );
    assert.equal(first.status, 0, output(first));
    const claim = readClaim(store, 153);
    assert.equal(claim.issue, 153);
    assert.equal(claim.sessionId, "sess-a");
    assert.equal(claim.branch, "feat/153-task-claims");
    assert.equal(claim.worktree, "/work/wt-153");
    assert.equal(claim.note, "owner note");
    assert.match(claim.createdAt, /^\d{4}-\d{2}-\d{2}T/);
    assert.match(claim.updatedAt, /^\d{4}-\d{2}-\d{2}T/);
    assert.ok(claim.updatedAt >= claim.createdAt);

    const second = runCliProcess(
      store,
      ["claim", "153", "--branch", "feat/153-other", "--worktree", "/work/wt-other"],
      { sessionId: "sess-b" },
    );
    assert.equal(second.status, 1);
    const message = output(second);
    assert.match(message, /sess-a/);
    assert.match(message, /feat\/153-task-claims/);
    assert.match(message, /\/work\/wt-153/);
    assert.match(message, /age: \d+[smhd]/);
    assert.equal(readClaim(store, 153).sessionId, "sess-a");
  } finally {
    store.cleanup();
  }
});

test("same session re-claim is idempotent and updates fields", () => {
  const store = makeStore();
  try {
    const first = runCliProcess(
      store,
      ["claim", "154", "--branch", "feat/154-first", "--worktree", "/work/154-a", "--note", "one"],
      { sessionId: "sess-a" },
    );
    assert.equal(first.status, 0, output(first));
    const before = readClaim(store, 154);

    const again = runCliProcess(
      store,
      ["claim", "154", "--branch", "feat/154-second", "--worktree", "/work/154-b", "--note", "two"],
      { sessionId: "sess-a" },
    );
    assert.equal(again.status, 0, output(again));
    const after = readClaim(store, 154);
    assert.equal(after.issue, 154);
    assert.equal(after.sessionId, "sess-a");
    assert.equal(after.branch, "feat/154-second");
    assert.equal(after.worktree, "/work/154-b");
    assert.equal(after.note, "two");
    assert.equal(after.createdAt, before.createdAt);
    assert.ok(after.updatedAt >= before.updatedAt);

    const repeat = runCliProcess(
      store,
      ["claim", "154", "--branch", "feat/154-second", "--worktree", "/work/154-b", "--note", "two"],
      { sessionId: "sess-a" },
    );
    assert.equal(repeat.status, 0, output(repeat));
    assert.deepEqual(readdirSync(join(store.claimDir, "claims")), ["154.json"]);
  } finally {
    store.cleanup();
  }
});

test("same-session re-claim without --worktree preserves the recorded worktree", () => {
  const store = makeStore();
  try {
    const first = runCliProcess(
      store,
      ["claim", "155", "--branch", "feat/155-a", "--worktree", "/work/155-a"],
      { sessionId: "sess-a" },
    );
    assert.equal(first.status, 0, output(first));
    const other = join(store.root, "other");
    mkdirSync(other, { recursive: true });
    const again = runCliProcess(
      store,
      ["claim", "155", "--branch", "feat/155-b"],
      { sessionId: "sess-a", cwd: other },
    );
    assert.equal(again.status, 0, output(again));
    const after = readClaim(store, 155);
    assert.equal(after.branch, "feat/155-b");
    assert.equal(after.worktree, "/work/155-a");
    const created = runCliProcess(
      store,
      ["claim", "156", "--branch", "feat/156-a"],
      { sessionId: "sess-a", cwd: other },
    );
    assert.equal(created.status, 0, output(created));
    assert.equal(readClaim(store, 156).worktree, other);
  } finally {
    store.cleanup();
  }
});

test("claim trims branch and worktree input", () => {
  const store = makeStore();
  try {
    const result = runCliProcess(
      store,
      ["claim", "157", "--branch", "  feat/157-trim  ", "--worktree", "  /work/157-trim  ", "--note", "ok"],
      { sessionId: "sess-a" },
    );
    assert.equal(result.status, 0, output(result));
    const claim = readClaim(store, 157);
    assert.equal(claim.branch, "feat/157-trim");
    assert.equal(claim.worktree, "/work/157-trim");
    const blank = runCliProcess(
      store,
      ["claim", "158", "--branch", "   "],
      { sessionId: "sess-a" },
    );
    assert.equal(blank.status, 1);
    assert.match(output(blank), /--branch is required/);
  } finally {
    store.cleanup();
  }
});

test("concurrent claims by two sessions have exactly one winner", async () => {
  for (let round = 0; round < 3; round++) {
    const store = makeStore();
    try {
      const issue = String(160 + round);
      const [a, b] = await Promise.all([
        spawnCliProcess(store, ["claim", issue, "--branch", `feat/${issue}-a`, "--worktree", `/work/${issue}-a`], {
          sessionId: "sess-a",
        }),
        spawnCliProcess(store, ["claim", issue, "--branch", `feat/${issue}-b`, "--worktree", `/work/${issue}-b`], {
          sessionId: "sess-b",
        }),
      ]);
      const results = [a, b];
      const winners = results.filter((result) => result.status === 0);
      const losers = results.filter((result) => result.status === 1);
      assert.equal(winners.length, 1, `round ${round}: ${JSON.stringify(results)}`);
      assert.equal(losers.length, 1, `round ${round}: ${JSON.stringify(results)}`);
      const claim = readClaim(store, Number(issue));
      if (a.status === 0) {
        assert.equal(claim.sessionId, "sess-a");
        assert.equal(claim.branch, `feat/${issue}-a`);
      } else {
        assert.equal(claim.sessionId, "sess-b");
        assert.equal(claim.branch, `feat/${issue}-b`);
      }
      assert.match(output(losers[0]), /claim conflict/);
    } finally {
      store.cleanup();
    }
  }
});

test("claim mutations leave no lock files after normal operations", () => {
  const store = makeStore();
  try {
    const claim = runCliProcess(
      store,
      ["claim", "225", "--branch", "feat/225-a", "--worktree", "/work/225-a"],
      { sessionId: "sess-a" },
    );
    assert.equal(claim.status, 0, output(claim));
    const update = runCliProcess(
      store,
      ["claim", "225", "--branch", "feat/225-b", "--worktree", "/work/225-b"],
      { sessionId: "sess-a" },
    );
    assert.equal(update.status, 0, output(update));
    const transfer = runCliProcess(
      store,
      ["transfer", "225", "--to", "sess-b"],
      { sessionId: "sess-a" },
    );
    assert.equal(transfer.status, 0, output(transfer));
    const release = runCliProcess(store, ["release", "225"], { sessionId: "sess-b" });
    assert.equal(release.status, 0, output(release));
    assert.deepEqual(readdirSync(join(store.claimDir, "claims")), []);
    assert.equal(existsSync(lockFile(store, 225)), false);
  } finally {
    store.cleanup();
  }
});

test("status ignores lock files in the claims directory", () => {
  const store = makeStore();
  try {
    mkdirSync(join(store.claimDir, "claims"), { recursive: true });
    writeFileSync(lockFile(store, 221), "123\n");
    const text = runCliProcess(store, ["status"]);
    assert.equal(text.status, 0, output(text));
    assert.match(text.stdout, /no active claims/);
    const json = runCliProcess(store, ["status", "--json"]);
    assert.equal(json.status, 0, output(json));
    assert.deepEqual(JSON.parse(json.stdout), []);
    assert.equal(existsSync(lockFile(store, 221)), true);
  } finally {
    store.cleanup();
  }
});

test("claim mutations fail with a bounded wait when the lock is held by another process", () => {
  const store = makeStore();
  const lock = lockFile(store, 220);
  try {
    mkdirSync(join(store.claimDir, "claims"), { recursive: true });
    writeFileSync(lock, `${process.pid}\n`);
    const blocked = runCliProcess(
      store,
      ["claim", "220", "--branch", "feat/220-a", "--worktree", "/work/220-a"],
      { sessionId: "sess-a", extraEnv: { S2MM_CLAIM_LOCK_TIMEOUT_MS: "50" } },
    );
    assert.equal(blocked.status, 1, output(blocked));
    assert.match(output(blocked), /could not acquire claim lock/i);
    assert.match(output(blocked), /within 50ms/);
    assert.equal(existsSync(claimFile(store, 220)), false);
    assert.equal(readFileSync(lock, "utf8"), `${process.pid}\n`);
    unlinkSync(lock);
    const claimed = runCliProcess(
      store,
      ["claim", "220", "--branch", "feat/220-a", "--worktree", "/work/220-a"],
      { sessionId: "sess-a" },
    );
    assert.equal(claimed.status, 0, output(claimed));
    assert.equal(existsSync(lock), false);
    assert.equal(existsSync(claimFile(store, 220)), true);
    const released = runCliProcess(store, ["release", "220"], { sessionId: "sess-a" });
    assert.equal(released.status, 0, output(released));
    assert.equal(existsSync(lock), false);
  } finally {
    store.cleanup();
  }
});

test("release --force refuses stale mutation when a new claim appears after read", () => {
  const store = makeStore();
  try {
    const first = runCliProcess(
      store,
      ["claim", "210", "--branch", "feat/210-old", "--worktree", "/work/210-old"],
      { sessionId: "sess-a" },
    );
    assert.equal(first.status, 0, output(first));
    const replacement = replacementClaim(210, "sess-new");
    let interleaved = false;
    assert.throws(
      () =>
        releaseClaim({
          claimDir: store.claimDir,
          issue: 210,
          sessionId: "sess-b",
          force: true,
          afterRead: ({ file }) => {
            writeFileSync(file, `${JSON.stringify(replacement, null, 2)}\n`);
            interleaved = true;
          },
        }),
      /changed concurrently/,
    );
    assert.equal(interleaved, true);
    assert.deepEqual(readClaim(store, 210), replacement);
    assert.equal(existsSync(lockFile(store, 210)), false);
  } finally {
    store.cleanup();
  }
});

test("same-session update refuses stale mutation when a new claim replaces the file", () => {
  const store = makeStore();
  try {
    const first = runCliProcess(
      store,
      ["claim", "211", "--branch", "feat/211-old", "--worktree", "/work/211-old"],
      { sessionId: "sess-a" },
    );
    assert.equal(first.status, 0, output(first));
    const replacement = replacementClaim(211, "sess-new");
    let interleaved = false;
    assert.throws(
      () =>
        claimTask({
          claimDir: store.claimDir,
          issue: 211,
          sessionId: "sess-a",
          branch: "feat/211-updated",
          worktree: "/work/211-updated",
          afterRead: ({ file }) => {
            writeFileSync(file, `${JSON.stringify(replacement, null, 2)}\n`);
            interleaved = true;
          },
        }),
      /changed concurrently/,
    );
    assert.equal(interleaved, true);
    assert.deepEqual(readClaim(store, 211), replacement);
    assert.equal(existsSync(lockFile(store, 211)), false);
  } finally {
    store.cleanup();
  }
});

test("release rejects non-owner and removes claim for owner", () => {
  const store = makeStore();
  try {
    const claim = runCliProcess(store, ["claim", "170", "--branch", "feat/170-a", "--worktree", "/work/170-a"], {
      sessionId: "sess-a",
    });
    assert.equal(claim.status, 0, output(claim));

    const denied = runCliProcess(store, ["release", "170"], { sessionId: "sess-b" });
    assert.equal(denied.status, 1);
    assert.match(output(denied), /sess-a/);
    assert.equal(existsSync(claimFile(store, 170)), true);

    const released = runCliProcess(store, ["release", "170"], { sessionId: "sess-a" });
    assert.equal(released.status, 0, output(released));
    assert.equal(existsSync(claimFile(store, 170)), false);
  } finally {
    store.cleanup();
  }
});

test("release --force removes another session's claim explicitly", () => {
  const store = makeStore();
  try {
    const claim = runCliProcess(store, ["claim", "171", "--branch", "feat/171-a", "--worktree", "/work/171-a"], {
      sessionId: "sess-a",
    });
    assert.equal(claim.status, 0, output(claim));

    const forced = runCliProcess(store, ["release", "171", "--force"], { sessionId: "sess-b" });
    assert.equal(forced.status, 0, output(forced));
    assert.equal(existsSync(claimFile(store, 171)), false);
  } finally {
    store.cleanup();
  }
});

test("transfer rejects non-owner and records an owner transfer", () => {
  const store = makeStore();
  try {
    const claim = runCliProcess(
      store,
      ["claim", "180", "--branch", "feat/180-a", "--worktree", "/work/180-a", "--note", "handoff"],
      { sessionId: "sess-a" },
    );
    assert.equal(claim.status, 0, output(claim));
    const before = readClaim(store, 180);

    const denied = runCliProcess(store, ["transfer", "180", "--to", "sess-b"], { sessionId: "sess-c" });
    assert.equal(denied.status, 1);
    assert.match(output(denied), /sess-a/);
    assert.equal(readClaim(store, 180).sessionId, "sess-a");
    assert.equal((readClaim(store, 180).transfers ?? []).length, 0);

    const transferred = runCliProcess(store, ["transfer", "180", "--to", "sess-b"], { sessionId: "sess-a" });
    assert.equal(transferred.status, 0, output(transferred));
    const after = readClaim(store, 180);
    assert.equal(after.sessionId, "sess-b");
    assert.equal(after.createdAt, before.createdAt);
    assert.ok(Array.isArray(after.transfers));
    assert.equal(after.transfers.length, 1);
    assert.equal(after.transfers[0].from, "sess-a");
    assert.equal(after.transfers[0].to, "sess-b");
    assert.match(after.transfers[0].at, /^\d{4}-\d{2}-\d{2}T/);

    const released = runCliProcess(store, ["release", "180"], { sessionId: "sess-b" });
    assert.equal(released.status, 0, output(released));
    assert.equal(existsSync(claimFile(store, 180)), false);
  } finally {
    store.cleanup();
  }
});

test("transfer trims the target session ID", () => {
  const store = makeStore();
  try {
    const claim = runCliProcess(
      store,
      ["claim", "181", "--branch", "feat/181-a", "--worktree", "/work/181-a"],
      { sessionId: "sess-a" },
    );
    assert.equal(claim.status, 0, output(claim));
    const transferred = runCliProcess(
      store,
      ["transfer", "181", "--to", "  sess-b  "],
      { sessionId: "sess-a" },
    );
    assert.equal(transferred.status, 0, output(transferred));
    const after = readClaim(store, 181);
    assert.equal(after.sessionId, "sess-b");
    assert.equal(after.transfers[0].to, "sess-b");
    const released = runCliProcess(store, ["release", "181"], { sessionId: "sess-b" });
    assert.equal(released.status, 0, output(released));
  } finally {
    store.cleanup();
  }
});

test("status lists and details active claims with age in text and json", () => {
  const store = makeStore();
  try {
    const first = runCliProcess(
      store,
      ["claim", "190", "--branch", "feat/190-a", "--worktree", "/work/190-a", "--note", "alpha"],
      { sessionId: "sess-a" },
    );
    assert.equal(first.status, 0, output(first));
    const second = runCliProcess(
      store,
      ["claim", "191", "--branch", "fix/191-b", "--worktree", "/work/191-b"],
      { sessionId: "sess-b" },
    );
    assert.equal(second.status, 0, output(second));

    const text = runCliProcess(store, ["status"]);
    assert.equal(text.status, 0, output(text));
    assert.match(text.stdout, /190/);
    assert.match(text.stdout, /sess-a/);
    assert.match(text.stdout, /feat\/190-a/);
    assert.match(text.stdout, /\/work\/190-a/);
    assert.match(text.stdout, /age: \d+[smhd]/);
    assert.match(text.stdout, /191/);
    assert.match(text.stdout, /sess-b/);

    const json = runCliProcess(store, ["status", "--json"]);
    assert.equal(json.status, 0, output(json));
    const claims = JSON.parse(json.stdout);
    assert.ok(Array.isArray(claims));
    assert.equal(claims.length, 2);
    assert.equal(claims[0].issue, 190);
    assert.equal(claims[0].sessionId, "sess-a");
    assert.equal(claims[0].branch, "feat/190-a");
    assert.equal(claims[0].worktree, "/work/190-a");
    assert.equal(claims[0].note, "alpha");
    assert.equal(typeof claims[0].ageSeconds, "number");
    assert.ok(claims[0].ageSeconds >= 0);
    assert.equal(claims[1].issue, 191);

    const detail = runCliProcess(store, ["status", "190"]);
    assert.equal(detail.status, 0, output(detail));
    assert.match(detail.stdout, /190/);
    assert.match(detail.stdout, /sess-a/);
    assert.match(detail.stdout, /age: \d+[smhd]/);

    const detailJson = runCliProcess(store, ["status", "190", "--json"]);
    assert.equal(detailJson.status, 0, output(detailJson));
    const single = JSON.parse(detailJson.stdout);
    assert.equal(single.issue, 190);
    assert.equal(single.sessionId, "sess-a");
    assert.equal(typeof single.ageSeconds, "number");
  } finally {
    store.cleanup();
  }
});

test("corrupted claim JSON produces a clear non-zero error and is not overwritten", () => {
  const store = makeStore();
  try {
    mkdirSync(join(store.claimDir, "claims"), { recursive: true });
    const file = claimFile(store, 195);
    writeFileSync(file, "{ not json");

    const status = runCliProcess(store, ["status"]);
    assert.equal(status.status, 1);
    assert.match(output(status), /corrupt/i);
    assert.match(output(status), /195/);
    assert.equal(readFileSync(file, "utf8"), "{ not json");

    const statusJson = runCliProcess(store, ["status", "--json"]);
    assert.equal(statusJson.status, 1);
    assert.match(output(statusJson), /corrupt/i);

    const claim = runCliProcess(store, ["claim", "195", "--branch", "feat/195-x"], { sessionId: "sess-a" });
    assert.equal(claim.status, 1);
    assert.match(output(claim), /corrupt/i);
    assert.equal(readFileSync(file, "utf8"), "{ not json");
  } finally {
    store.cleanup();
  }
});

test("resolveClaimDir uses S2MM_CLAIM_DIR override or git common dir plus s2mm", () => {
  const calls = [];
  const runGit = (args) => {
    calls.push(args);
    return "../repo/.git\n";
  };
  assert.equal(
    resolveClaimDir({ env: {}, cwd: "/tmp/x/workspace", runGit }),
    "/tmp/x/repo/.git/s2mm",
  );
  assert.deepEqual(calls, [["rev-parse", "--git-common-dir"]]);
  assert.equal(
    resolveClaimDir({
      env: { S2MM_CLAIM_DIR: "/tmp/claims" },
      cwd: "/tmp/x",
      runGit: () => {
        throw new Error("git must not run when S2MM_CLAIM_DIR is set");
      },
    }),
    "/tmp/claims",
  );
});

test("resolveLockTimeoutMs defaults for empty, whitespace and invalid values", () => {
  assert.equal(resolveLockTimeoutMs(undefined), 5000);
  assert.equal(resolveLockTimeoutMs(""), 5000);
  assert.equal(resolveLockTimeoutMs("   "), 5000);
  assert.equal(resolveLockTimeoutMs("abc"), 5000);
  assert.equal(resolveLockTimeoutMs("-1"), 5000);
  assert.equal(resolveLockTimeoutMs("Infinity"), 5000);
  assert.equal(resolveLockTimeoutMs("250"), 250);
  assert.equal(resolveLockTimeoutMs("0"), 0);
});

test("preflight passes on a clean fixture and reports json shape", () => {
  const store = makeStore();
  try {
    const fixture = {
      prs: [
        {
          number: 200,
          title: "fix: other work (#152)",
          body: "closes #152",
          headRefName: "fix/152-other",
        },
      ],
      branches: ["feat/152-other", "main"],
      worktrees: ["/work/152-other"],
    };
    const text = runCoreCli(["preflight", "153"], makePreflightOptions(store, fixture));
    assert.equal(text.status, 0, text.output);
    assert.match(text.stdout, /no conflicts/i);

    const json = runCoreCli(["preflight", "153", "--json"], makePreflightOptions(store, fixture));
    assert.equal(json.status, 0, json.output);
    const report = JSON.parse(json.stdout);
    assert.equal(report.issue, 153);
    assert.equal(report.ok, true);
    assert.equal(report.sessionId, "sess-a");
    assert.equal(report.incomplete, false);
    assert.deepEqual(report.conflicts, []);
    assert.ok(Array.isArray(report.warnings));
  } finally {
    store.cleanup();
  }
});

test("preflight fails incomplete when GitHub checks fail", () => {
  const store = makeStore();
  try {
    for (const [failGh, expected] of [
      ["issue", /issue #153 state/],
      ["pr", /open PRs/],
    ]) {
      const result = runCoreCli(["preflight", "153"], makePreflightOptions(store, { failGh }));
      assert.equal(result.status, 1, `${failGh}: ${result.output}`);
      assert.match(result.output, /preflight incomplete/i);
      assert.doesNotMatch(result.output, /preflight ok/i);
      assert.match(result.output, expected);
      const json = runCoreCli(["preflight", "153", "--json"], makePreflightOptions(store, { failGh }));
      assert.equal(json.status, 1);
      const report = JSON.parse(json.stdout);
      assert.equal(report.ok, false);
      assert.equal(report.incomplete, true);
      assert.deepEqual(report.conflicts, []);
      assert.equal(report.warnings.length, 1);
      assert.equal(report.warnings[0].type, "gh-error");
      assert.match(report.warnings[0].message, expected);
    }
  } finally {
    store.cleanup();
  }
});

test("preflight fails incomplete when git checks fail", () => {
  const store = makeStore();
  try {
    for (const [failGit, expected] of [
      ["for-each-ref", /local and remote-tracking branches/],
      ["worktree", /git worktrees/],
    ]) {
      const result = runCoreCli(["preflight", "153"], makePreflightOptions(store, { failGit }));
      assert.equal(result.status, 1, `${failGit}: ${result.output}`);
      assert.match(result.output, /preflight incomplete/i);
      assert.doesNotMatch(result.output, /preflight ok/i);
      assert.match(result.output, expected);
      const json = runCoreCli(["preflight", "153", "--json"], makePreflightOptions(store, { failGit }));
      assert.equal(json.status, 1);
      const report = JSON.parse(json.stdout);
      assert.equal(report.ok, false);
      assert.equal(report.incomplete, true);
      assert.deepEqual(report.conflicts, []);
      assert.equal(report.warnings.length, 1);
      assert.equal(report.warnings[0].type, "git-error");
      assert.match(report.warnings[0].message, expected);
    }
  } finally {
    store.cleanup();
  }
});

test("preflight reports a corrupted claim as a claim-error conflict", () => {
  const store = makeStore();
  try {
    mkdirSync(join(store.claimDir, "claims"), { recursive: true });
    writeFileSync(claimFile(store, 153), "{ not json");
    const result = runCoreCli(["preflight", "153"], makePreflightOptions(store));
    assert.equal(result.status, 1);
    assert.match(result.output, /claim-error/);
    const json = runCoreCli(["preflight", "153", "--json"], makePreflightOptions(store));
    assert.equal(json.status, 1);
    const report = JSON.parse(json.stdout);
    assert.equal(report.ok, false);
    assert.equal(report.incomplete, false);
    assert.equal(report.conflicts.length, 1);
    assert.equal(report.conflicts[0].type, "claim-error");
    assert.match(report.conflicts[0].message, /corrupt/i);
  } finally {
    store.cleanup();
  }
});

test("preflight reports a closed issue", () => {
  const store = makeStore();
  try {
    const result = runCoreCli(["preflight", "153"], makePreflightOptions(store, { issueState: "CLOSED" }));
    assert.equal(result.status, 1);
    assert.match(result.output, /closed/i);
    assert.match(result.output, /153/);

    const json = runCoreCli(["preflight", "153", "--json"], makePreflightOptions(store, { issueState: "CLOSED" }));
    assert.equal(json.status, 1);
    const report = JSON.parse(json.stdout);
    assert.equal(report.ok, false);
    assert.equal(report.conflicts[0].type, "issue-closed");
  } finally {
    store.cleanup();
  }
});

test("preflight reports an open PR referencing the issue", () => {
  const store = makeStore();
  try {
    const fixture = {
      prs: [
        {
          number: 201,
          title: "feat: task claims (#153)",
          body: "closes #153",
          headRefName: "feat/153-task-claims",
        },
        {
          number: 202,
          title: "chore: other work (#152)",
          body: "",
          headRefName: "chore/152-other",
        },
      ],
    };
    const result = runCoreCli(["preflight", "153"], makePreflightOptions(store, fixture));
    assert.equal(result.status, 1);
    assert.match(result.output, /201/);
    assert.match(result.output, /open PR/i);
    assert.doesNotMatch(result.output, /202/);

    const json = runCoreCli(["preflight", "153", "--json"], makePreflightOptions(store, fixture));
    assert.equal(json.status, 1);
    const report = JSON.parse(json.stdout);
    assert.equal(report.conflicts.length, 1);
    assert.equal(report.conflicts[0].type, "open-pr");
    assert.equal(report.conflicts[0].pr, 201);
  } finally {
    store.cleanup();
  }
});

test("preflight reports a branch matching the issue number", () => {
  const store = makeStore();
  try {
    const fixture = {
      branches: ["feat/153-task-claims", "feat/152-other", "fix/1530-not-mine"],
    };
    const result = runCoreCli(["preflight", "153"], makePreflightOptions(store, fixture));
    assert.equal(result.status, 1);
    assert.match(result.output, /feat\/153-task-claims/);

    const json = runCoreCli(["preflight", "153", "--json"], makePreflightOptions(store, fixture));
    assert.equal(json.status, 1);
    const report = JSON.parse(json.stdout);
    assert.equal(report.conflicts.length, 1);
    assert.equal(report.conflicts[0].type, "branch");
    assert.equal(report.conflicts[0].branch, "feat/153-task-claims");
  } finally {
    store.cleanup();
  }
});

test("preflight reports a remote-tracking branch matching the issue number", () => {
  const store = makeStore();
  try {
    const fixture = {
      branches: ["main"],
      remoteBranches: ["origin/feat/153-pushed", "origin/feat/152-other", "upstream/fix/1530-not-mine"],
    };
    const result = runCoreCli(["preflight", "153"], makePreflightOptions(store, fixture));
    assert.equal(result.status, 1);
    assert.match(result.output, /remote branch origin\/feat\/153-pushed/);
    const json = runCoreCli(["preflight", "153", "--json"], makePreflightOptions(store, fixture));
    assert.equal(json.status, 1);
    const report = JSON.parse(json.stdout);
    assert.equal(report.conflicts.length, 1);
    assert.equal(report.conflicts[0].type, "branch");
    assert.equal(report.conflicts[0].branch, "origin/feat/153-pushed");
  } finally {
    store.cleanup();
  }
});

test("preflight reports a worktree matching the issue number", () => {
  const store = makeStore();
  try {
    const fixture = {
      worktrees: ["/work/153-task-claims", "/work/152-other"],
    };
    const result = runCoreCli(["preflight", "153"], makePreflightOptions(store, fixture));
    assert.equal(result.status, 1);
    assert.match(result.output, /\/work\/153-task-claims/);

    const json = runCoreCli(["preflight", "153", "--json"], makePreflightOptions(store, fixture));
    assert.equal(json.status, 1);
    const report = JSON.parse(json.stdout);
    assert.equal(report.conflicts.length, 1);
    assert.equal(report.conflicts[0].type, "worktree");
    assert.equal(report.conflicts[0].worktree, "/work/153-task-claims");
  } finally {
    store.cleanup();
  }
});

test("preflight reports another session's active claim but allows the same session", () => {
  const store = makeStore();
  try {
    const claim = runCliProcess(
      store,
      ["claim", "153", "--branch", "feat/153-b", "--worktree", "/work/153-b", "--note", "busy"],
      { sessionId: "sess-b" },
    );
    assert.equal(claim.status, 0, output(claim));

    const conflict = runCoreCli(["preflight", "153"], makePreflightOptions(store, { sessionId: "sess-a" }));
    assert.equal(conflict.status, 1);
    const message = conflict.output;
    assert.match(message, /sess-b/);
    assert.match(message, /feat\/153-b/);
    assert.match(message, /\/work\/153-b/);
    assert.match(message, /age: \d+[smhd]/);

    const json = runCoreCli(["preflight", "153", "--json"], makePreflightOptions(store, { sessionId: "sess-a" }));
    assert.equal(json.status, 1);
    const report = JSON.parse(json.stdout);
    assert.equal(report.ok, false);
    assert.equal(report.conflicts.length, 1);
    assert.equal(report.conflicts[0].type, "active-claim");
    assert.equal(report.conflicts[0].sessionId, "sess-b");

    const sameSession = runCoreCli(["preflight", "153"], makePreflightOptions(store, { sessionId: "sess-b" }));
    assert.equal(sameSession.status, 0, sameSession.output);
  } finally {
    store.cleanup();
  }
});

test("preflight is read-only for git, GitHub fixtures and stored claims", () => {
  const store = makeStore();
  try {
    const claim = runCliProcess(
      store,
      ["claim", "153", "--branch", "feat/153-b", "--worktree", "/work/153-b", "--note", "busy"],
      { sessionId: "sess-b" },
    );
    assert.equal(claim.status, 0, output(claim));
    const file = claimFile(store, 153);
    const heldLock = lockFile(store, 153);
    writeFileSync(heldLock, "held\n");
    const beforeContent = readFileSync(file, "utf8");
    const beforeEntries = readdirSync(join(store.claimDir, "claims"));

    const options = makePreflightOptions(store, {
      sessionId: "sess-a",
      prs: [{ number: 201, title: "feat: task claims (#153)", body: "", headRefName: "feat/153-task-claims" }],
      branches: ["feat/153-task-claims"],
      worktrees: ["/work/153-task-claims"],
    });
    const result = runCoreCli(["preflight", "153", "--json"], options);
    assert.equal(result.status, 1);

    assert.equal(readFileSync(file, "utf8"), beforeContent);
    assert.equal(readFileSync(heldLock, "utf8"), "held\n");
    assert.deepEqual(readdirSync(join(store.claimDir, "claims")), beforeEntries);
    assert.deepEqual(options.gitCalls, [
      ["for-each-ref", "--format=%(refname:short)", "refs/heads", "refs/remotes"],
      ["worktree", "list", "--porcelain"],
    ]);
    assert.deepEqual(options.ghCalls, [
      ["issue", "view", "153", "--json", "state,number,title"],
      ["pr", "list", "--state", "open", "--limit", "1000", "--json", "number,title,headRefName,body"],
    ]);
  } finally {
    store.cleanup();
  }
});
