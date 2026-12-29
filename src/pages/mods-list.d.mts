import type { ListEntry, ModView } from "../types";

export type Filter = "all" | "enabled" | "disabled" | "updates" | "issues";
export type SeparatorMode = "filter" | "showAll" | "hide";
export type ModStatus = "danger" | "info" | "ok";

export interface SeparatorSummary {
  mods: number;
  wins: number;
  loses: number;
  updates: number;
  warning: boolean;
  childStatus: ModStatus | null;
}

export type SeparatorEntry = Extract<ListEntry, { kind: "separator" }>;

export type Row =
  | { kind: "mod"; mod: ModView }
  | { kind: "separator"; separator: SeparatorEntry; count: number };

export interface ModGroup {
  separator: SeparatorEntry | null;
  mods: ModView[];
}

export interface BuildRowsInput {
  groups: ModGroup[];
  filtering: boolean;
  sepMode: SeparatorMode;
  collapsible: boolean;
  matchingModIds: ReadonlySet<string>;
  query: string;
}

export const MENU_KEY_BACKGROUND: string;
export function separatorMenuKey(id: string): string;
export function separatorIdFromMenuKey(key: string | null): string | null;
export function modIdFromMenuKey(key: string | null): string | null;

export function hasIssue(m: ModView): boolean;
export function modStatus(m: ModView): ModStatus | null;
export function statusColor(status: ModStatus | null): string | null;
export function mostSevereStatus(statuses: ModStatus[]): ModStatus | null;
export function summarizeGroup(children: ModView[]): SeparatorSummary;
export function duplicatePair(mods: readonly ModView[]): readonly [ModView, ModView] | null;
export function matchingModIds(mods: readonly ModView[], query: string, filter: Filter): Set<string>;
export function buildChildrenBySeparator(
  entries: readonly ListEntry[],
  modById: ReadonlyMap<string, ModView>,
): Map<string, ModView[]>;
export function buildGroups(
  entries: readonly ListEntry[],
  modById: ReadonlyMap<string, ModView>,
): ModGroup[];
export function buildRows(input: BuildRowsInput): Row[];
export function dragReorderIds(
  entries: readonly ListEntry[],
  activeId: string,
  overId: string,
): string[] | null;
