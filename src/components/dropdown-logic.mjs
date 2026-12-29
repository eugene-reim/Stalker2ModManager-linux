/**
 * Pure positioning, navigation and focus-policy helpers shared by every
 * dropdown surface. Plain ESM so Node 20 tests can import it directly; the
 * TypeScript declarations live in dropdown-logic.d.mts.
 */

export function computeDropdownPosition({
  anchor,
  menuHeight,
  menuWidth,
  viewport,
  align = "start",
  margin = 8,
  offset = 4,
}) {
  const anchorWidth = anchor.width ?? Math.max(0, anchor.right - anchor.left);
  const width = menuWidth ?? anchorWidth;
  const belowSpace = viewport.height - anchor.bottom - offset - margin;
  const aboveSpace = anchor.top - offset - margin;
  const placement = belowSpace >= menuHeight || belowSpace >= aboveSpace ? "bottom" : "top";
  const maxHeight = Math.max(0, Math.floor(placement === "bottom" ? belowSpace : aboveSpace));
  const renderedHeight = Math.min(menuHeight, maxHeight);
  let top = placement === "bottom" ? anchor.bottom + offset : anchor.top - offset - renderedHeight;
  const maxTop = viewport.height - margin - renderedHeight;
  if (top > maxTop) top = maxTop;
  if (top < margin) top = margin;

  const rawLeft = align === "end" ? anchor.right - width : anchor.left;
  const maxLeft = viewport.width - margin - width;
  let left = rawLeft;
  if (left > maxLeft) left = maxLeft;
  if (left < margin) left = margin;

  return { left, top, placement, maxHeight };
}

// The submenu surface uses the same 4px padding as the root menu, so offsetting
// its top by that inset aligns the first submenu row with the anchor row.
const SUBMENU_TOP_INSET = 4;

// `offset` controls only the horizontal gap between anchor and submenu; the
// vertical top uses SUBMENU_TOP_INSET.
export function computeSubmenuPosition({
  anchor,
  menuHeight,
  menuWidth,
  viewport,
  margin = 8,
  offset = 4,
}) {
  const rightLeft = anchor.right + offset;
  const leftLeft = anchor.left - offset - menuWidth;
  const fitsRight = rightLeft + menuWidth <= viewport.width - margin;
  const fitsLeft = leftLeft >= margin;
  let side;
  let left;
  if (fitsRight) {
    side = "right";
    left = rightLeft;
  } else if (fitsLeft) {
    side = "left";
    left = leftLeft;
  } else {
    const rightSpace = viewport.width - anchor.right - offset - margin;
    const leftSpace = anchor.left - offset - margin;
    side = rightSpace >= leftSpace ? "right" : "left";
    left = side === "right" ? viewport.width - margin - menuWidth : margin;
  }
  const maxLeft = Math.max(margin, viewport.width - margin - menuWidth);
  left = Math.min(Math.max(left, margin), maxLeft);

  const maxHeight = Math.max(0, viewport.height - margin * 2);
  const renderedHeight = Math.min(menuHeight, maxHeight);
  let top = anchor.top - SUBMENU_TOP_INSET;
  if (top + renderedHeight > viewport.height - margin) {
    top = viewport.height - margin - renderedHeight;
  }
  if (top < margin) top = margin;

  return { left, top, side, maxHeight };
}

export function initialActiveIndex(items) {
  const checked = items.findIndex((item) => item.checked && !item.disabled);
  if (checked !== -1) return checked;
  const first = items.findIndex((item) => !item.disabled);
  return first === -1 ? null : first;
}

export function edgeActiveIndex(items, fromEnd) {
  if (fromEnd) {
    for (let index = items.length - 1; index >= 0; index -= 1) {
      if (!items[index].disabled) return index;
    }
    return null;
  }
  for (let index = 0; index < items.length; index += 1) {
    if (!items[index].disabled) return index;
  }
  return null;
}

export function nextActiveIndex(items, active, delta) {
  if (!items.length) return null;
  const currentValid =
    active !== null && active >= 0 && active < items.length && !items[active].disabled ? active : null;
  if (delta === 0) return currentValid;
  if (currentValid === null) return edgeActiveIndex(items, delta < 0);
  const direction = Math.sign(delta);
  let index = currentValid;
  for (let step = 0; step < Math.abs(delta); step += 1) {
    do {
      index = (index + direction + items.length) % items.length;
    } while (items[index].disabled);
  }
  return index;
}

export function typeaheadIndex(items, query, startIndex, includeStart = false) {
  const needle = query.trim().toLowerCase();
  if (!needle || !items.length) return null;
  const start =
    startIndex === null || startIndex < 0
      ? 0
      : includeStart
        ? startIndex % items.length
        : (startIndex + 1) % items.length;
  const find = (match) => {
    for (let offset = 0; offset < items.length; offset += 1) {
      const index = (start + offset) % items.length;
      const item = items[index];
      if (item.disabled) continue;
      if (match(item.label.toLowerCase())) return index;
    }
    return null;
  };
  return find((label) => label.startsWith(needle)) ?? find((label) => label.includes(needle));
}

export function nextTypeaheadQuery(buffer, input) {
  const char = input.toLowerCase();
  if (char.length !== 1) return { query: buffer, cycle: false, extend: false };
  const cycle = buffer.length > 0 && [...buffer].every((existing) => existing === char);
  return {
    query: cycle ? char : buffer + char,
    cycle,
    extend: buffer.length > 0 && !cycle,
  };
}

export function shouldResetTypeahead(key) {
  return key === "ArrowDown" || key === "ArrowUp" || key === "Home" || key === "End";
}

export const DROPDOWN_MAX_WIDTH = 352;
export const DROPDOWN_VIEWPORT_MARGIN = 8;

export function clampDropdownMinWidth(minWidth, viewportWidth) {
  const viewportCap = Math.max(0, viewportWidth - DROPDOWN_VIEWPORT_MARGIN * 2);
  return Math.max(0, Math.min(minWidth, DROPDOWN_MAX_WIDTH, viewportCap));
}

export function shouldRestoreFocus(reason) {
  return reason === "escape" || reason === "select";
}
