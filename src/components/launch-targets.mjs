import { matchingProfile, toolLabel } from "./launch-settings-draft.mjs";

export const GAME_TARGET_ID = "game";

export function buildLaunchTargets(state, gameFallbackLabel) {
  const profile = matchingProfile(state);
  const targets = [];
  if (!profile?.hidden) {
    targets.push({
      id: GAME_TARGET_ID,
      kind: "game",
      label: (profile?.title ?? "").trim() || gameFallbackLabel,
      iconKey: GAME_TARGET_ID,
    });
  }
  const tools = Array.isArray(state?.externalTools) ? state.externalTools : [];
  for (const tool of tools) {
    if (!tool || tool.hidden) continue;
    const id = typeof tool.id === "string" ? tool.id.trim() : "";
    if (!id) continue;
    targets.push({
      id,
      kind: "tool",
      label: toolLabel(tool) || tool.name?.trim() || id,
      iconKey: id,
    });
  }
  return targets;
}

export function resolveLaunchTarget(targets, selectedId) {
  if (!Array.isArray(targets) || targets.length === 0) return null;
  return targets.find((target) => target.id === selectedId) ?? targets[0];
}

export function orderedMenuTargets(targets, selectedId) {
  const selected = resolveLaunchTarget(targets, selectedId);
  if (!selected) return [];
  return [selected, ...targets.filter((target) => target.id !== selected.id)];
}
