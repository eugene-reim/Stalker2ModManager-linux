export interface SettingsSaveQueueOptions<TSettings, TState extends { settings: TSettings }> {
  /** Latest settings known when the queue is created. Defaults to null. */
  initialSettings?: TSettings | null;
  /** Persists the complete next settings object and returns the new app state on success. */
  save: (nextSettings: TSettings) => Promise<TState | null | undefined>;
  /** Called with the returned app state after a successful save. */
  onSaved?: (nextState: TState) => void;
}

export type SettingsPatch<TSettings> = Partial<TSettings> | ((base: TSettings) => TSettings);

export interface SettingsSaveQueue<TSettings, TState extends { settings: TSettings }> {
  /** Queues one update. Resolves true on success and false on failure. */
  save: (patch: SettingsPatch<TSettings>, fallback: TSettings) => Promise<boolean>;
  /** Syncs an external state update into the base for queued saves. */
  setLatest: (settings: TSettings | null) => void;
  /** Returns the latest saved settings, or null before the first sync/save. */
  getLatest: () => TSettings | null;
}

export function createSettingsSaveQueue<TSettings, TState extends { settings: TSettings }>(
  options: SettingsSaveQueueOptions<TSettings, TState>,
): SettingsSaveQueue<TSettings, TState>;
