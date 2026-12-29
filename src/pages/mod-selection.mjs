/**
 * Pure selection helpers shared by the UI and Node tests.
 * Renaming a mod renames its library folder, so the mod id changes.
 */

/**
 * Resolve the edited mod's id in the state returned by update_mod.
 * Returns the old id when no rename happened, the single new id when the
 * folder was renamed, or null when the new id cannot be identified.
 */
export function renamedModId(previousIds, nextIds, oldId) {
  if (nextIds.includes(oldId)) return oldId;
  const previous = new Set(previousIds);
  const added = nextIds.filter((id) => !previous.has(id));
  return added.length === 1 ? added[0] : null;
}
