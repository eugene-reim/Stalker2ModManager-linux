/**
 * Pure draft helpers for LaunchSettingsDialog. Plain ESM so node:test can
 * import it directly; TypeScript declarations live in
 * launch-settings-draft.d.mts.
 */

export function matchingProfile(state) {
  const profile = state?.settings?.gameProfile ?? null;
  const gamePath = state?.game?.path ?? null;
  return profile && gamePath && profile.root === gamePath ? profile : null;
}

export function saveFailureNotice(state, message) {
  return {
    message,
    showProfileAction: matchingProfile(state) === null,
  };
}

export function initialDraft(state) {
  const profile = matchingProfile(state);
  const tools = Array.isArray(state?.externalTools) ? state.externalTools : [];
  return {
    game: {
      name: profile?.title ?? "",
      exe: profile?.exe ?? state?.game?.exe ?? "Stalker2.exe",
      workDir: profile?.workDir ?? null,
      args: state?.settings?.launchArgs ?? "",
      hidden: profile?.hidden ?? false,
    },
    tools: tools.map((tool) => ({
      id: tool.id,
      name: tool.name ?? "",
      path: tool.path ?? "",
      args: tool.args ?? "",
      workDir: tool.workDir ?? null,
      hidden: tool.hidden ?? false,
    })),
  };
}

export function emptyToolDraft(id) {
  return { id, name: "", path: "", args: "", workDir: null, hidden: false };
}

function normalizedTool(tool) {
  return {
    id: tool.id ?? "",
    name: tool.name ?? "",
    path: tool.path ?? "",
    args: tool.args ?? "",
    workDir: tool.workDir ?? "",
    hidden: Boolean(tool.hidden),
  };
}

function normalizedDraft(draft) {
  return {
    game: {
      name: draft.game.name ?? "",
      exe: draft.game.exe ?? "",
      workDir: draft.game.workDir ?? "",
      args: draft.game.args ?? "",
      hidden: Boolean(draft.game.hidden),
    },
    tools: (draft.tools ?? []).map(normalizedTool),
  };
}

export function isDraftDirty(draft, saved) {
  if (!draft || !saved) return false;
  return JSON.stringify(normalizedDraft(draft)) !== JSON.stringify(normalizedDraft(saved));
}

export function cleanDraft(draft) {
  const workDir = (value) => {
    const trimmed = (value ?? "").trim();
    return trimmed ? trimmed : null;
  };
  return {
    game: {
      name: draft.game.name.trim(),
      exe: draft.game.exe.trim(),
      workDir: workDir(draft.game.workDir),
      args: draft.game.args.trim(),
      hidden: Boolean(draft.game.hidden),
    },
    tools: draft.tools.map((tool) => ({
      id: tool.id.trim(),
      name: tool.name.trim(),
      path: tool.path.trim(),
      args: tool.args.trim(),
      workDir: workDir(tool.workDir),
      hidden: Boolean(tool.hidden),
    })),
  };
}

export function updateGameDraft(draft, patch) {
  return { ...draft, game: { ...draft.game, ...patch } };
}

export function updateToolDraft(draft, id, patch) {
  return {
    ...draft,
    tools: draft.tools.map((tool) => (tool.id === id ? { ...tool, ...patch } : tool)),
  };
}

export function addToolDraft(draft, tool) {
  return { ...draft, tools: [...draft.tools, tool] };
}

export function removeToolDraft(draft, id) {
  return { ...draft, tools: draft.tools.filter((tool) => tool.id !== id) };
}

export function moveToolDraft(draft, id, delta) {
  const index = draft.tools.findIndex((tool) => tool.id === id);
  const target = index + delta;
  if (index < 0 || target < 0 || target >= draft.tools.length) return draft;
  const tools = [...draft.tools];
  [tools[index], tools[target]] = [tools[target], tools[index]];
  return { ...draft, tools };
}

export function toolLabel(tool) {
  const name = (tool?.name ?? "").trim();
  if (name) return name;
  const path = (tool?.path ?? "").trim().replace(/[\\/]+$/, "");
  if (!path) return "";
  const base = path.split(/[\\/]/).pop() ?? "";
  return base.replace(/\.[^.]+$/, "") || base;
}
