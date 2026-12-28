/**
 * Pure positioning, navigation and focus-policy helpers shared by every
 * dropdown surface. No DOM access so the logic runs under `node --test`.
 */

export interface DropdownAnchor {
  left: number;
  top: number;
  right: number;
  bottom: number;
  width?: number;
  height?: number;
}

export interface DropdownViewport {
  width: number;
  height: number;
}

export interface ComputeDropdownPositionInput {
  anchor: DropdownAnchor;
  menuHeight: number;
  menuWidth?: number;
  viewport: DropdownViewport;
  align?: "start" | "end";
  margin?: number;
  offset?: number;
}

export interface DropdownPosition {
  left: number;
  top: number;
  placement: "bottom" | "top";
  maxHeight: number;
}

export function computeDropdownPosition({
  anchor,
  menuHeight,
  menuWidth,
  viewport,
  align = "start",
  margin = 8,
  offset = 4,
}: ComputeDropdownPositionInput): DropdownPosition {
  const anchorWidth = anchor.width ?? Math.max(0, anchor.right - anchor.left);
  const width = menuWidth ?? anchorWidth;
  const belowSpace = viewport.height - anchor.bottom - offset - margin;
  const aboveSpace = anchor.top - offset - margin;
  const placement: "bottom" | "top" = belowSpace >= menuHeight || belowSpace >= aboveSpace ? "bottom" : "top";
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

export interface DropdownNavItem {
  label: string;
  disabled?: boolean;
  checked?: boolean;
}

export function initialActiveIndex(items: readonly DropdownNavItem[]): number | null {
  const checked = items.findIndex((item) => item.checked && !item.disabled);
  if (checked !== -1) return checked;
  const first = items.findIndex((item) => !item.disabled);
  return first === -1 ? null : first;
}

export function edgeActiveIndex(items: readonly DropdownNavItem[], fromEnd: boolean): number | null {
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

export function nextActiveIndex(
  items: readonly DropdownNavItem[],
  active: number | null,
  delta: number,
): number | null {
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

export function typeaheadIndex(
  items: readonly DropdownNavItem[],
  query: string,
  startIndex: number | null,
): number | null {
  const needle = query.trim().toLowerCase();
  if (!needle || !items.length) return null;
  const start = startIndex === null || startIndex < 0 ? 0 : (startIndex + 1) % items.length;
  const find = (match: (label: string) => boolean): number | null => {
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

export const DROPDOWN_MAX_WIDTH = 352;
export const DROPDOWN_VIEWPORT_MARGIN = 8;

export function clampDropdownMinWidth(minWidth: number, viewportWidth: number): number {
  const viewportCap = Math.max(0, viewportWidth - DROPDOWN_VIEWPORT_MARGIN * 2);
  return Math.max(0, Math.min(minWidth, DROPDOWN_MAX_WIDTH, viewportCap));
}

export type FocusRestoreReason = "escape" | "select" | "outside" | "tab" | "blur";
export type DropdownDismissReason = FocusRestoreReason | "toggle" | "resize" | "scroll";

export function shouldRestoreFocus(reason: DropdownDismissReason): boolean {
  return reason === "escape" || reason === "select";
}
