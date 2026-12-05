// Fixed read-only Git operations for the reviewer. This is not a sandbox:
// it trusts this script, Node, Git on PATH, the repository and host environment.
import { spawnSync } from "node:child_process";

const [operation, ...args] = process.argv.slice(2);
const oid = (value) => /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/.test(value ?? "");
const path = (value) =>
  typeof value === "string" &&
  value.length > 0 &&
  !/^[/-]/.test(value) &&
  !/[\x00-\x1f\x7f\\:]/.test(value) &&
  value.split("/").every((part) => part !== "" && part !== "." && part !== "..");

let command;
let commits = [];
if (["diff", "files", "log", "merge-base"].includes(operation) &&
    args.length === 2 && args.every(oid)) {
  const [base, head] = args;
  commits = [base, head];
  if (operation === "diff") {
    command = ["diff", "--no-ext-diff", "--no-textconv", "--no-color", "--submodule=short", base, head, "--"];
  } else if (operation === "files") {
    command = ["diff", "--no-ext-diff", "--no-textconv", "--no-color", "--name-status", base, head, "--"];
  } else if (operation === "log") {
    command = ["log", "--no-color", "--no-notes", "--no-show-signature", "--format=fuller", `${base}..${head}`, "--"];
  } else {
    command = ["merge-base", base, head];
  }
} else if (operation === "commit" && args.length === 1 && oid(args[0])) {
  commits = [args[0]];
  command = ["show", "--no-patch", "--no-notes", "--no-color", "--no-show-signature", "--format=fuller", args[0], "--"];
} else if (operation === "file" && args.length === 2 && oid(args[0]) && path(args[1])) {
  commits = [args[0]];
  command = ["cat-file", "blob", `${args[0]}:${args[1]}`];
} else if (operation === "head" && args.length === 0) {
  command = ["rev-parse", "--verify", "HEAD"];
} else if (operation === "contains" && args.length === 1 && oid(args[0])) {
  commits = [args[0]];
  command = ["branch", "--no-color", "--contains", args[0]];
} else {
  console.error("Invalid reviewer-git request");
  process.exit(2);
}

// Ignore inherited Git redirection/config variables. Repository-local config
// remains trusted, except that external diff and textconv are disabled above.
const env = Object.fromEntries(
  Object.entries(process.env).filter(([key]) => !key.startsWith("GIT_"))
);
Object.assign(env, {
  GIT_CONFIG_NOSYSTEM: "1",
  GIT_CONFIG_GLOBAL: "/dev/null",
  GIT_NO_REPLACE_OBJECTS: "1",
  GIT_NO_LAZY_FETCH: "1",
  GIT_OPTIONAL_LOCKS: "0",
  GIT_PAGER: "cat",
  GIT_TERMINAL_PROMPT: "0",
});
const prefix = ["--no-pager", "-c", "core.fsmonitor=false"];
if (commits.length) {
  const format = spawnSync("git", [...prefix, "rev-parse", "--show-object-format=storage"], {
    env, encoding: "utf8",
  });
  const width = format.status === 0 ? { sha1: 40, sha256: 64 }[format.stdout.trim()] : undefined;
  if (!width || commits.some((id) => id.length !== width)) {
    console.error("Invalid reviewer-git commit ID");
    process.exit(2);
  }
  for (const id of commits) {
    const type = spawnSync("git", [...prefix, "cat-file", "-t", id], { env, encoding: "utf8" });
    if (type.status !== 0 || type.stdout.trim() !== "commit") {
      console.error("Invalid reviewer-git commit ID");
      process.exit(2);
    }
  }
}
const result = spawnSync("git", [...prefix, ...command], {
  env,
  stdio: "inherit",
});
if (result.error) {
  console.error(result.error.message);
  process.exit(1);
}
process.exit(result.status ?? 1);
