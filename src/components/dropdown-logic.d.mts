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

export interface DropdownNavItem {
  label: string;
  disabled?: boolean;
  checked?: boolean;
}

export function computeDropdownPosition(input: ComputeDropdownPositionInput): DropdownPosition;

export interface ComputeSubmenuPositionInput {
  /** Bounding box of the root menu row that anchors the submenu. */
  anchor: DropdownAnchor;
  /** Full height of the submenu surface before viewport capping. */
  menuHeight: number;
  /** Full width of the submenu surface; required to flip and clamp sides. */
  menuWidth: number;
  /** Current browser viewport size. */
  viewport: DropdownViewport;
  /** Minimum gap between the submenu and viewport edges. Defaults to 8. */
  margin?: number;
  /**
   * Horizontal gap between the anchor row and the submenu; does not affect
   * vertical alignment. Defaults to 4.
   */
  offset?: number;
}

export interface DropdownSubmenuPosition {
  left: number;
  top: number;
  side: "left" | "right";
  maxHeight: number;
}

export function computeSubmenuPosition(input: ComputeSubmenuPositionInput): DropdownSubmenuPosition;

export function initialActiveIndex(items: readonly DropdownNavItem[]): number | null;

export function edgeActiveIndex(items: readonly DropdownNavItem[], fromEnd: boolean): number | null;

export function nextActiveIndex(
  items: readonly DropdownNavItem[],
  active: number | null,
  delta: number,
): number | null;

export function typeaheadIndex(
  items: readonly DropdownNavItem[],
  query: string,
  startIndex: number | null,
  includeStart?: boolean,
): number | null;

export interface TypeaheadQueryStep {
  query: string;
  cycle: boolean;
  extend: boolean;
}

export function nextTypeaheadQuery(buffer: string, input: string): TypeaheadQueryStep;

export function shouldResetTypeahead(key: string): boolean;

export const DROPDOWN_MAX_WIDTH: 352;
export const DROPDOWN_VIEWPORT_MARGIN: 8;

export function clampDropdownMinWidth(minWidth: number, viewportWidth: number): number;

export type FocusRestoreReason = "escape" | "select" | "outside" | "tab" | "blur";
export type DropdownDismissReason = FocusRestoreReason | "toggle" | "resize" | "scroll";

export function shouldRestoreFocus(reason: DropdownDismissReason): boolean;
