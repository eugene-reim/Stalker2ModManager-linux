export interface LaunchArgsSync {
  args: string;
  syncedSavedArgs: string;
}

export function syncLaunchArgs(localArgs: string, syncedSavedArgs: string, savedArgs: string): LaunchArgsSync;
export function launchArgsButtonDisabled(localArgs: string, savedArgs: string): boolean;
