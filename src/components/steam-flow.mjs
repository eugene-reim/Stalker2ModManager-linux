/** Pure launch-flow decisions for Steam auto offline mode. */

export function steamPreflightNeeded(platform, autoStartOffline) {
  return platform === "steam" && autoStartOffline === true;
}

/**
 * Decide the next step of a game launch.
 *
 * `check` is the fresh `steam_launch_check` result. `onlineChoice` is the
 * answer of the online-Steam dialog and `downloadsChoice` the answer of the
 * active downloads warning.
 */
export function steamLaunchStep({
  platform,
  autoStartOffline,
  check,
  onlineChoice,
  downloadsChoice,
}) {
  if (!steamPreflightNeeded(platform, autoStartOffline)) {
    return { kind: "launch", choice: "auto" };
  }
  if (!check || check.client !== "runningOnline") {
    return { kind: "launch", choice: "auto" };
  }
  if (!onlineChoice) {
    return { kind: "askOnline" };
  }
  if (onlineChoice === "cancel") {
    return { kind: "cancel" };
  }
  if (onlineChoice === "continueOnline") {
    return { kind: "launch", choice: "continueOnline" };
  }
  if (onlineChoice !== "restartOffline") {
    return { kind: "cancel" };
  }
  const downloads = Array.isArray(check.downloads) ? check.downloads : [];
  if (downloads.length === 0) {
    return { kind: "launch", choice: "restartOffline" };
  }
  if (!downloadsChoice) {
    return { kind: "askDownloads" };
  }
  if (downloadsChoice === "confirm") {
    return { kind: "launch", choice: "restartOffline" };
  }
  return { kind: "cancel" };
}

export function steamDownloadPercent(download) {
  if (!download || !Number.isFinite(download.totalBytes) || download.totalBytes <= 0) return 0;
  const downloaded = Number.isFinite(download.downloadedBytes) ? download.downloadedBytes : 0;
  const percent = Math.round((downloaded / download.totalBytes) * 100);
  return Math.max(0, Math.min(100, percent));
}
