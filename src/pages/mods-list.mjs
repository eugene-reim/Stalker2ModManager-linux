/**
 * Pure mod-list helpers shared by ModsPage and Node tests.
 * Plain ESM; declarations live in mods-list.d.mts.
 */

export const MENU_KEY_BACKGROUND = "menu:background";
const MENU_KEY_SEPARATOR_PREFIX = "menu:separator:";

export const separatorMenuKey = (id) => `${MENU_KEY_SEPARATOR_PREFIX}${id}`;

export const separatorIdFromMenuKey = (key) =>
  key?.startsWith(MENU_KEY_SEPARATOR_PREFIX) ? key.slice(MENU_KEY_SEPARATOR_PREFIX.length) : null;

export const modIdFromMenuKey = (key) =>
  key && key !== MENU_KEY_BACKGROUND && separatorIdFromMenuKey(key) === null ? key : null;

export function hasIssue(m) {
  return m.needsSetup || m.plan.files === 0 || (m.enabled && m.conflicts.loses > 0);
}

export function modStatus(m) {
  if (m.conflicts.loses > 0 || hasIssue(m)) return "danger";
  if (m.update?.available) return "info";
  if (m.conflicts.wins > 0) return "ok";
  return null;
}

export function statusColor(status) {
  switch (status) {
    case "danger":
      return "var(--color-danger)";
    case "info":
      return "var(--color-info)";
    case "ok":
      return "var(--color-ok)";
    default:
      return null;
  }
}

export function mostSevereStatus(statuses) {
  if (statuses.includes("danger")) return "danger";
  if (statuses.includes("info")) return "info";
  if (statuses.includes("ok")) return "ok";
  return null;
}

export function summarizeGroup(children) {
  let wins = 0;
  let loses = 0;
  let updates = 0;
  let warning = false;
  const statuses = [];
  for (const child of children) {
    wins += child.conflicts.wins;
    loses += child.conflicts.loses;
    if (child.update?.available) updates += 1;
    if (
      child.needsSetup ||
      child.plan.files === 0 ||
      child.conflicts.loses > 0 ||
      child.update?.available
    ) {
      warning = true;
    }
    const status = modStatus(child);
    if (status) statuses.push(status);
  }
  return {
    mods: children.length,
    wins,
    loses,
    updates,
    warning,
    childStatus: mostSevereStatus(statuses),
  };
}

export function duplicatePair(mods) {
  const norm = (name) => name.toLowerCase().replace(/[^a-z0-9]/g, "");
  const enabled = mods.filter((m) => m.enabled && !m.generatedFrom);
  for (let i = 0; i < enabled.length; i++) {
    for (let j = i + 1; j < enabled.length; j++) {
      const a = norm(enabled[i].name);
      const b = norm(enabled[j].name);
      if (a === b) return [enabled[i], enabled[j]];
      if (a.replace(/p$/, "") === b.replace(/p$/, "") && (/(_| )p$/i.test(enabled[i].name) || /(_| )p$/i.test(enabled[j].name))) {
        return [enabled[i], enabled[j]];
      }
    }
  }
  return null;
}

export function matchingModIds(mods, query, filter) {
  const q = query.trim().toLowerCase();
  const ids = new Set();
  for (const m of mods) {
    if (q && !`${m.name} ${m.author ?? ""} ${m.category ?? ""}`.toLowerCase().includes(q)) continue;
    let ok = true;
    switch (filter) {
      case "enabled":
        ok = m.enabled;
        break;
      case "disabled":
        ok = !m.enabled;
        break;
      case "updates":
        ok = !!m.update?.available;
        break;
      case "issues":
        ok = hasIssue(m);
        break;
      default:
        ok = true;
    }
    if (ok) ids.add(m.id);
  }
  return ids;
}

export function buildChildrenBySeparator(entries, modById) {
  const map = new Map();
  let current = null;
  for (const entry of entries) {
    if (entry.kind === "separator") {
      current = entry.id;
      map.set(current, []);
    } else {
      const mod = modById.get(entry.id);
      if (mod && current) map.get(current).push(mod);
    }
  }
  return map;
}

export function buildGroups(entries, modById) {
  const result = [{ separator: null, mods: [] }];
  for (const entry of entries) {
    if (entry.kind === "separator") {
      result.push({ separator: entry, mods: [] });
    } else {
      const mod = modById.get(entry.id);
      if (mod) result[result.length - 1].mods.push(mod);
    }
  }
  return result.filter((group) => group.separator || group.mods.length > 0);
}

export function buildRows({ groups, filtering, sepMode, collapsible, matchingModIds: matchingIds, query }) {
  const out = [];
  if (!filtering) {
    for (const group of groups) {
      if (group.separator) {
        out.push({ kind: "separator", separator: group.separator, count: group.mods.length });
      }
      if (group.separator && collapsible && group.separator.collapsed) continue;
      for (const mod of group.mods) out.push({ kind: "mod", mod });
    }
    return out;
  }
  if (sepMode === "hide") {
    for (const group of groups) {
      for (const mod of group.mods) {
        if (matchingIds.has(mod.id)) out.push({ kind: "mod", mod });
      }
    }
    return out;
  }
  const q = query.trim().toLowerCase();
  for (const group of groups) {
    const matching = group.mods.filter((mod) => matchingIds.has(mod.id));
    if (group.separator) {
      const nameMatches = q.length > 0 && group.separator.name.toLowerCase().includes(q);
      if (sepMode === "showAll" || nameMatches || matching.length > 0) {
        out.push({ kind: "separator", separator: group.separator, count: group.mods.length });
      }
    }
    for (const mod of matching) out.push({ kind: "mod", mod });
  }
  return out;
}

// Mirrors @dnd-kit/sortable's arrayMove for validated non-negative indices,
// keeping this pure helper free of the UI dependency.
function arrayMoveIds(ids, from, to) {
  const next = [...ids];
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  return next;
}

export function dragReorderIds(entries, activeId, overId) {
  if (activeId === overId) return null;
  const ids = entries.map((entry) => entry.id);
  const from = ids.indexOf(activeId);
  const to = ids.indexOf(overId);
  if (from < 0 || to < 0) return null;
  const activeEntry = entries[from];
  const overEntry = entries[to];
  if (activeEntry.kind === "mod" && overEntry.kind === "separator") {
    const remaining = ids.filter((id) => id !== activeId);
    const separatorIndex = remaining.indexOf(overId);
    const byId = new Map(entries.map((entry) => [entry.id, entry]));
    let insertAt = remaining.length;
    for (let i = separatorIndex + 1; i < remaining.length; i++) {
      if (byId.get(remaining[i])?.kind === "separator") {
        insertAt = i;
        break;
      }
    }
    remaining.splice(insertAt, 0, activeId);
    return remaining;
  }
  return arrayMoveIds(ids, from, to);
}
