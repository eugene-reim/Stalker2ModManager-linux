import type { AppState, GameLaunchTargetDraft, LaunchTargetsDraft, SavedLaunchProfile, ToolLaunchTargetDraft } from "../types";

export interface LaunchSaveFailureNotice {
  message: string;
  showProfileAction: boolean;
}

export function matchingProfile(state: AppState | null | undefined): SavedLaunchProfile | null;
export function saveFailureNotice(state: AppState | null | undefined, message: string): LaunchSaveFailureNotice;
export function initialDraft(state: AppState | null | undefined): LaunchTargetsDraft;
export function emptyToolDraft(id: string): ToolLaunchTargetDraft;
export function isDraftDirty(draft: LaunchTargetsDraft | null, saved: LaunchTargetsDraft | null): boolean;
export function cleanDraft(draft: LaunchTargetsDraft): LaunchTargetsDraft;
export function updateGameDraft(draft: LaunchTargetsDraft, patch: Partial<GameLaunchTargetDraft>): LaunchTargetsDraft;
export function updateToolDraft(
  draft: LaunchTargetsDraft,
  id: string,
  patch: Partial<ToolLaunchTargetDraft>,
): LaunchTargetsDraft;
export function addToolDraft(draft: LaunchTargetsDraft, tool: ToolLaunchTargetDraft): LaunchTargetsDraft;
export function removeToolDraft(draft: LaunchTargetsDraft, id: string): LaunchTargetsDraft;
export function moveToolDraft(draft: LaunchTargetsDraft, id: string, delta: number): LaunchTargetsDraft;
export function toolLabel(tool: Pick<ToolLaunchTargetDraft, "name" | "path"> | null | undefined): string;
