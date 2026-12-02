// Injects the project state into every model request.
//
// Convention: a project keeps a short `docs/STATE.md` (or `STATE.md`) with the
// current branch/PR, active work, next steps and gotchas. The file is read
// fresh (with a small cache) so compaction cannot drop it.
//
// If the file is missing the plugin is a silent no-op.
//
// Project-local copy: OpenCode V2 discovers `.opencode/plugins/*.js` from the
// project root. It uses the same `{ id, setup }` + `ctx.session.hook` shape as
// the former global `project-state` plugin.

import { readFile } from "node:fs/promises";
import { join } from "node:path";

const MAX_CHARS = 8000;
const TTL_MS = 5000;
const MARKER = "<!-- project-state -->";

export default {
  id: "s2mm-state-context",
  async setup(ctx) {
    // V1 has no session hook domain; stay a quiet no-op there.
    if (!ctx?.session || typeof ctx.session.hook !== "function") return;

    let cache = { at: 0, text: "" };

    const load = async () => {
      if (Date.now() - cache.at < TTL_MS) return cache.text;
      const root = ctx.location?.project?.directory ?? ctx.location?.directory ?? process.cwd();
      let text = "";
      for (const candidate of [join(root, "docs/STATE.md"), join(root, "STATE.md")]) {
        text = await readFile(candidate, "utf8").catch(() => "");
        if (text) break;
      }
      cache = { at: Date.now(), text: text.slice(0, MAX_CHARS) };
      return cache.text;
    };

    const inject = async (event) => {
      try {
        const text = await load();
        if (!text) return;
        const already =
          (event.system ?? []).some((part) => typeof part?.text === "string" && part.text.includes(MARKER)) ||
          (event.messages ?? []).some(
            (message) =>
              Array.isArray(message.content) && message.content.some((part) => part?.type === "text" && part.text?.includes(MARKER)),
          );
        if (already) return;
        const block = {
          type: "text",
          text: `${MARKER}\n<project-state source="docs/STATE.md">\n${text}\n</project-state>`,
        };
        if (Array.isArray(event.system)) {
          event.system.push(block);
          return;
        }
        const firstUser = event.messages?.find((message) => message.role === "user");
        if (firstUser && Array.isArray(firstUser.content)) {
          firstUser.content.unshift(block);
        }
      } catch (error) {
        console.error("[s2mm-state-context] inject failed:", error);
      }
    };

    for (const hook of ["context", "compaction", "generate"]) {
      try {
        await ctx.session.hook(hook, inject);
      } catch (error) {
        console.error(`[s2mm-state-context] hook ${hook} failed:`, error);
      }
    }
  },
};
