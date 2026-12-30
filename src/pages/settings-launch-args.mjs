/**
 * Reconciles the Settings launch-arguments input with persisted state.
 * Plain ESM so node:test can import it directly; TypeScript declarations live
 * in settings-launch-args.d.mts.
 *
 * Only a changed persisted value replaces local state, so an unrelated
 * settings save preserves unsaved edits in the input.
 */
export function syncLaunchArgs(localArgs, syncedSavedArgs, savedArgs) {
  if (savedArgs === syncedSavedArgs) {
    return { args: localArgs, syncedSavedArgs };
  }
  return { args: savedArgs, syncedSavedArgs: savedArgs };
}

export function launchArgsButtonDisabled(localArgs, savedArgs) {
  return localArgs === savedArgs;
}
