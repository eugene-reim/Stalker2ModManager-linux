/**
 * Serialized settings save queue extracted from SettingsPage. Plain ESM so
 * node:test can import it directly; TypeScript declarations live in
 * settings-save-queue.d.mts.
 *
 * Each save waits for the previous one, builds its update from the latest
 * saved settings (or the supplied fallback), updates the latest only after a
 * successful server result, and resolves false on failure without breaking
 * the queue.
 */

export function createSettingsSaveQueue({ initialSettings = null, save, onSaved }) {
  let latest = initialSettings;
  let queue = Promise.resolve();

  return {
    save(patch, fallback) {
      const task = queue.then(async () => {
        try {
          const base = latest ?? fallback;
          const nextSettings = typeof patch === "function" ? patch(base) : { ...base, ...patch };
          const next = await save(nextSettings);
          if (!next) return false;
          latest = next.settings;
          if (onSaved) onSaved(next);
          return true;
        } catch {
          return false;
        }
      });
      queue = task.then(
        () => undefined,
        () => undefined,
      );
      return task;
    },
    setLatest(settings) {
      latest = settings;
    },
    getLatest() {
      return latest;
    },
  };
}
