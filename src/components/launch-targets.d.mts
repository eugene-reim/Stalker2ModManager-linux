import type { AppState } from "../types";

export type LaunchTargetKind = "game" | "tool";

export interface LaunchTarget {
  id: string;
  kind: LaunchTargetKind;
  label: string;
  iconKey: string;
}

export const GAME_TARGET_ID: "game";
export function buildLaunchTargets(state: AppState | null | undefined, gameFallbackLabel: string): LaunchTarget[];
export function resolveLaunchTarget(targets: readonly LaunchTarget[], selectedId: string | null | undefined): LaunchTarget | null;
export function orderedMenuTargets(targets: readonly LaunchTarget[], selectedId: string | null | undefined): LaunchTarget[];
