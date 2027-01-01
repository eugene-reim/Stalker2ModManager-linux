import type {
  Platform,
  SteamDownload,
  SteamLaunchCheck,
  SteamLaunchChoice,
} from "../types";

export type OnlineSteamChoice = "cancel" | "continueOnline" | "restartOffline";
export type DownloadsSteamChoice = "cancel" | "confirm";

export type SteamLaunchStep =
  | { kind: "launch"; choice: SteamLaunchChoice }
  | { kind: "askOnline" }
  | { kind: "askDownloads" }
  | { kind: "cancel" };

export interface SteamLaunchStepInput {
  platform: Platform | null | undefined;
  autoStartOffline: boolean;
  check?: Pick<SteamLaunchCheck, "client" | "downloads"> | null;
  onlineChoice?: OnlineSteamChoice | null;
  downloadsChoice?: DownloadsSteamChoice | null;
}

export function steamPreflightNeeded(
  platform: Platform | null | undefined,
  autoStartOffline: boolean,
): boolean;
export function steamLaunchStep(input: SteamLaunchStepInput): SteamLaunchStep;
export function steamDownloadPercent(
  download: Pick<SteamDownload, "downloadedBytes" | "totalBytes"> | null | undefined,
): number;
