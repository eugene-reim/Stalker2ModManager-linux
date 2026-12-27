import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { Button, Checkbox, Field, Input, Toggle } from "./ui";
import { Select } from "./Select";
import { t, type MessageKey } from "../i18n";
import type { MangoHudSettings } from "../types";

type BooleanKey = {
  [K in keyof MangoHudSettings]: MangoHudSettings[K] extends boolean ? K : never;
}[keyof MangoHudSettings];
type MetricKey = Exclude<BooleanKey, "enabled" | "compact" | "horizontal" | "textOutline">;

const GROUPS: { title: MessageKey; metrics: { key: MetricKey; label: MessageKey; hint: MessageKey }[] }[] = [
  {
    title: "settings.mangohud.group.fps",
    metrics: [
      { key: "fps", label: "settings.mangohud.fps.label", hint: "settings.mangohud.fps.hint" },
      { key: "frameTiming", label: "settings.mangohud.frameTiming.label", hint: "settings.mangohud.frameTiming.hint" },
      { key: "low1Percent", label: "settings.mangohud.low1Percent.label", hint: "settings.mangohud.low1Percent.hint" },
      { key: "low01Percent", label: "settings.mangohud.low01Percent.label", hint: "settings.mangohud.low01Percent.hint" },
      { key: "frameCount", label: "settings.mangohud.frameCount.label", hint: "settings.mangohud.frameCount.hint" },
      { key: "refreshRate", label: "settings.mangohud.refreshRate.label", hint: "settings.mangohud.refreshRate.hint" },
    ],
  },
  {
    title: "settings.mangohud.group.gpu",
    metrics: [
      { key: "gpuStats", label: "settings.mangohud.gpuStats.label", hint: "settings.mangohud.gpuStats.hint" },
      { key: "gpuTemp", label: "settings.mangohud.gpuTemp.label", hint: "settings.mangohud.gpuTemp.hint" },
      {
        key: "gpuJunctionTemp",
        label: "settings.mangohud.gpuJunctionTemp.label",
        hint: "settings.mangohud.gpuJunctionTemp.hint",
      },
      { key: "gpuCoreClock", label: "settings.mangohud.gpuCoreClock.label", hint: "settings.mangohud.gpuCoreClock.hint" },
      { key: "gpuMemClock", label: "settings.mangohud.gpuMemClock.label", hint: "settings.mangohud.gpuMemClock.hint" },
      { key: "gpuPower", label: "settings.mangohud.gpuPower.label", hint: "settings.mangohud.gpuPower.hint" },
      { key: "gpuFan", label: "settings.mangohud.gpuFan.label", hint: "settings.mangohud.gpuFan.hint" },
    ],
  },
  {
    title: "settings.mangohud.group.cpu",
    metrics: [
      { key: "cpuStats", label: "settings.mangohud.cpuStats.label", hint: "settings.mangohud.cpuStats.hint" },
      { key: "cpuTemp", label: "settings.mangohud.cpuTemp.label", hint: "settings.mangohud.cpuTemp.hint" },
      { key: "cpuMhz", label: "settings.mangohud.cpuMhz.label", hint: "settings.mangohud.cpuMhz.hint" },
      { key: "cpuPower", label: "settings.mangohud.cpuPower.label", hint: "settings.mangohud.cpuPower.hint" },
      { key: "coreLoad", label: "settings.mangohud.coreLoad.label", hint: "settings.mangohud.coreLoad.hint" },
      { key: "coreBars", label: "settings.mangohud.coreBars.label", hint: "settings.mangohud.coreBars.hint" },
    ],
  },
  {
    title: "settings.mangohud.group.memory",
    metrics: [
      { key: "vram", label: "settings.mangohud.vram.label", hint: "settings.mangohud.vram.hint" },
      { key: "ram", label: "settings.mangohud.ram.label", hint: "settings.mangohud.ram.hint" },
      { key: "swap", label: "settings.mangohud.swap.label", hint: "settings.mangohud.swap.hint" },
      { key: "procmem", label: "settings.mangohud.procmem.label", hint: "settings.mangohud.procmem.hint" },
    ],
  },
  {
    title: "settings.mangohud.group.system",
    metrics: [
      { key: "gpuName", label: "settings.mangohud.gpuName.label", hint: "settings.mangohud.gpuName.hint" },
      { key: "vulkanDriver", label: "settings.mangohud.vulkanDriver.label", hint: "settings.mangohud.vulkanDriver.hint" },
      { key: "wine", label: "settings.mangohud.wine.label", hint: "settings.mangohud.wine.hint" },
      { key: "engineVersion", label: "settings.mangohud.engineVersion.label", hint: "settings.mangohud.engineVersion.hint" },
      {
        key: "throttlingStatus",
        label: "settings.mangohud.throttlingStatus.label",
        hint: "settings.mangohud.throttlingStatus.hint",
      },
      { key: "time", label: "settings.mangohud.time.label", hint: "settings.mangohud.time.hint" },
      { key: "battery", label: "settings.mangohud.battery.label", hint: "settings.mangohud.battery.hint" },
      { key: "resolution", label: "settings.mangohud.resolution.label", hint: "settings.mangohud.resolution.hint" },
    ],
  },
];

const METRIC_KEYS: MetricKey[] = GROUPS.flatMap((group) => group.metrics.map((metric) => metric.key));

function presetMetrics(enabled: MetricKey[]): Record<MetricKey, boolean> {
  const values = {} as Record<MetricKey, boolean>;
  for (const key of METRIC_KEYS) values[key] = enabled.includes(key);
  return values;
}

const GAME_METRICS: MetricKey[] = ["fps", "frameTiming", "low1Percent", "gpuStats", "gpuTemp", "cpuStats"];

const PRESETS: { id: "min" | "game" | "detailed"; label: MessageKey; metrics: Record<MetricKey, boolean> }[] = [
  { id: "min", label: "settings.mangohud.presets.min", metrics: presetMetrics(["fps"]) },
  { id: "game", label: "settings.mangohud.presets.game", metrics: presetMetrics(GAME_METRICS) },
  {
    id: "detailed",
    label: "settings.mangohud.presets.detailed",
    metrics: presetMetrics([
      ...GAME_METRICS,
      "low01Percent",
      "frameCount",
      "gpuJunctionTemp",
      "gpuCoreClock",
      "gpuPower",
      "gpuFan",
      "vram",
      "cpuTemp",
      "cpuMhz",
      "cpuPower",
      "coreLoad",
      "ram",
      "swap",
      "procmem",
      "wine",
      "engineVersion",
      "throttlingStatus",
    ]),
  },
];

const POSITIONS: { value: string; label: MessageKey }[] = [
  { value: "top-left", label: "settings.mangohud.position.topLeft" },
  { value: "top-right", label: "settings.mangohud.position.topRight" },
  { value: "top-center", label: "settings.mangohud.position.topCenter" },
  { value: "bottom-left", label: "settings.mangohud.position.bottomLeft" },
  { value: "bottom-right", label: "settings.mangohud.position.bottomRight" },
];

function parseFontSizeDraft(text: string): number | null {
  const trimmed = text.trim();
  const parsed = Number(trimmed);
  if (!trimmed || !Number.isFinite(parsed)) return null;
  return Math.min(48, Math.max(10, Math.round(parsed)));
}

function parseAlphaDraft(text: string): number | null {
  const trimmed = text.trim();
  const parsed = Number(trimmed);
  if (!trimmed || !Number.isFinite(parsed)) return null;
  return Math.min(1, Math.max(0, parsed));
}

function parseFpsLimitDraft(text: string): number | null {
  const trimmed = text.trim();
  const parsed = Number(trimmed);
  if (!trimmed || !Number.isFinite(parsed) || !Number.isInteger(parsed) || parsed < 0) return null;
  return parsed;
}

function CheckRow({
  label,
  hint,
  checked,
  onChange,
}: {
  label: string;
  hint: string;
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <label className="flex cursor-pointer items-start gap-2.5">
      <span className="mt-0.5 shrink-0">
        <Checkbox checked={checked} onChange={onChange} label={label} />
      </span>
      <span className="min-w-0">
        <span className="block text-[13px] font-medium leading-5">{label}</span>
        <span className="block text-xs leading-relaxed text-muted">{hint}</span>
      </span>
    </label>
  );
}

export function MangoHudPanel({
  settings,
  onSave,
}: {
  settings: MangoHudSettings;
  onSave: (patch: Partial<MangoHudSettings>) => Promise<boolean>;
}) {
  const [installed, setInstalled] = useState<boolean | null>(null);
  const [fontSize, setFontSize] = useState(String(settings.fontSize));
  const [alpha, setAlpha] = useState(String(settings.backgroundAlpha));
  const [fpsLimit, setFpsLimit] = useState(String(settings.fpsLimit));
  const [extra, setExtra] = useState(settings.extra);
  const pendingRef = useRef<MangoHudSettings>(settings);
  const latestPropsRef = useRef<MangoHudSettings>(settings);
  const queueRef = useRef<Promise<void>>(Promise.resolve());
  const pendingCountRef = useRef(0);
  const queuedPatchesRef = useRef<{ patch: Partial<MangoHudSettings> }[]>([]);
  const draftsRef = useRef({
    fontSize: String(settings.fontSize),
    alpha: String(settings.backgroundAlpha),
    fpsLimit: String(settings.fpsLimit),
    extra: settings.extra,
  });
  const dirtyRef = useRef({
    fontSize: false,
    alpha: false,
    fpsLimit: false,
    extra: false,
  });

  useEffect(() => {
    let alive = true;
    api
      .checkMangoHud()
      .then((value) => {
        if (alive) setInstalled(value);
      })
      .catch(() => {
        if (alive) setInstalled(null);
      });
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    latestPropsRef.current = settings;
    if (pendingCountRef.current === 0) pendingRef.current = settings;
  }, [settings]);

  useEffect(() => {
    const next = String(settings.fontSize);
    if (!dirtyRef.current.fontSize || draftsRef.current.fontSize === next) {
      draftsRef.current.fontSize = next;
      setFontSize(next);
      if (dirtyRef.current.fontSize) dirtyRef.current.fontSize = false;
    }
  }, [settings.fontSize]);

  useEffect(() => {
    const next = String(settings.backgroundAlpha);
    if (!dirtyRef.current.alpha || draftsRef.current.alpha === next) {
      draftsRef.current.alpha = next;
      setAlpha(next);
      if (dirtyRef.current.alpha) dirtyRef.current.alpha = false;
    }
  }, [settings.backgroundAlpha]);

  useEffect(() => {
    const next = String(settings.fpsLimit);
    if (!dirtyRef.current.fpsLimit || draftsRef.current.fpsLimit === next) {
      draftsRef.current.fpsLimit = next;
      setFpsLimit(next);
      if (dirtyRef.current.fpsLimit) dirtyRef.current.fpsLimit = false;
    }
  }, [settings.fpsLimit]);

  useEffect(() => {
    if (!dirtyRef.current.extra || draftsRef.current.extra === settings.extra) {
      draftsRef.current.extra = settings.extra;
      setExtra(settings.extra);
      if (dirtyRef.current.extra) dirtyRef.current.extra = false;
    }
  }, [settings.extra]);

  const flushDrafts = (): Partial<MangoHudSettings> => {
    const patch: Partial<MangoHudSettings> = {};
    const current = pendingRef.current;
    const fontSizeValue = parseFontSizeDraft(draftsRef.current.fontSize);
    if (fontSizeValue !== null && fontSizeValue !== current.fontSize) {
      patch.fontSize = fontSizeValue;
    }
    const alphaValue = parseAlphaDraft(draftsRef.current.alpha);
    if (alphaValue !== null && alphaValue !== current.backgroundAlpha) {
      patch.backgroundAlpha = alphaValue;
    }
    const fpsValue = parseFpsLimitDraft(draftsRef.current.fpsLimit);
    if (fpsValue !== null && fpsValue !== current.fpsLimit) {
      patch.fpsLimit = fpsValue;
    }
    if (draftsRef.current.extra !== current.extra) patch.extra = draftsRef.current.extra;
    return patch;
  };

  const fieldHasPendingSave = (key: keyof MangoHudSettings) =>
    queuedPatchesRef.current.some((entry) => key in entry.patch);

  const restoreAfterFailure = (
    failedPatch: Partial<MangoHudSettings>,
    remainingPatches: Partial<MangoHudSettings>[],
  ) => {
    let restored: MangoHudSettings = { ...latestPropsRef.current };
    for (const patch of remainingPatches) restored = { ...restored, ...patch };
    pendingRef.current = restored;

    if (
      failedPatch.fontSize !== undefined &&
      parseFontSizeDraft(draftsRef.current.fontSize) === failedPatch.fontSize
    ) {
      const value = String(latestPropsRef.current.fontSize);
      draftsRef.current.fontSize = value;
      setFontSize(value);
      dirtyRef.current.fontSize = false;
    }
    if (
      failedPatch.backgroundAlpha !== undefined &&
      parseAlphaDraft(draftsRef.current.alpha) === failedPatch.backgroundAlpha
    ) {
      const value = String(latestPropsRef.current.backgroundAlpha);
      draftsRef.current.alpha = value;
      setAlpha(value);
      dirtyRef.current.alpha = false;
    }
    if (
      failedPatch.fpsLimit !== undefined &&
      parseFpsLimitDraft(draftsRef.current.fpsLimit) === failedPatch.fpsLimit
    ) {
      const value = String(latestPropsRef.current.fpsLimit);
      draftsRef.current.fpsLimit = value;
      setFpsLimit(value);
      dirtyRef.current.fpsLimit = false;
    }
    if (failedPatch.extra !== undefined && draftsRef.current.extra === failedPatch.extra) {
      const value = latestPropsRef.current.extra;
      draftsRef.current.extra = value;
      setExtra(value);
      dirtyRef.current.extra = false;
    }
  };

  const enqueueSave = (patch: Partial<MangoHudSettings>, next: MangoHudSettings) => {
    pendingRef.current = next;
    pendingCountRef.current += 1;
    const entry = { patch };
    queuedPatchesRef.current.push(entry);
    queueRef.current = queueRef.current.then(async () => {
      let saved = false;
      try {
        saved = await onSave(patch);
      } catch {
        saved = false;
      }
      queuedPatchesRef.current = queuedPatchesRef.current.filter((item) => item !== entry);
      pendingCountRef.current -= 1;
      if (!saved) {
        restoreAfterFailure(
          patch,
          queuedPatchesRef.current.map((item) => item.patch),
        );
      }
    });
  };

  const saveChange = (patch: Partial<MangoHudSettings>) => {
    const effectivePatch: Partial<MangoHudSettings> = { ...flushDrafts(), ...patch };
    if (Object.keys(effectivePatch).length === 0) return;
    const next: MangoHudSettings = { ...pendingRef.current, ...effectivePatch };
    const changed = (Object.keys(effectivePatch) as (keyof MangoHudSettings)[]).some(
      (key) => next[key] !== pendingRef.current[key],
    );
    if (!changed) return;
    enqueueSave(effectivePatch, next);
  };

  const toggleBoolean = (key: "enabled" | "compact" | "horizontal" | "textOutline") => {
    const patch: Partial<MangoHudSettings> = {};
    patch[key] = !pendingRef.current[key];
    saveChange(patch);
  };

  const toggleMetric = (key: MetricKey) => {
    const patch: Partial<MangoHudSettings> = {};
    patch[key] = !pendingRef.current[key];
    saveChange(patch);
  };

  const applyPreset = (metrics: Record<MetricKey, boolean>) => {
    if (METRIC_KEYS.every((key) => pendingRef.current[key] === metrics[key])) return;
    const patch: Partial<MangoHudSettings> = {};
    for (const key of METRIC_KEYS) patch[key] = metrics[key];
    saveChange(patch);
  };

  const activePreset = PRESETS.find((preset) => METRIC_KEYS.every((key) => settings[key] === preset.metrics[key]))?.id ?? "custom";

  const changeFontSize = (value: string) => {
    draftsRef.current.fontSize = value;
    dirtyRef.current.fontSize = true;
    setFontSize(value);
  };

  const changeAlpha = (value: string) => {
    draftsRef.current.alpha = value;
    dirtyRef.current.alpha = true;
    setAlpha(value);
  };

  const changeFpsLimit = (value: string) => {
    draftsRef.current.fpsLimit = value;
    dirtyRef.current.fpsLimit = true;
    setFpsLimit(value);
  };

  const changeExtra = (value: string) => {
    draftsRef.current.extra = value;
    dirtyRef.current.extra = true;
    setExtra(value);
  };

  const commitFontSize = () => {
    const parsed = parseFontSizeDraft(draftsRef.current.fontSize);
    const current = pendingRef.current.fontSize;
    if (parsed === null) {
      const reset = String(current);
      draftsRef.current.fontSize = reset;
      setFontSize(reset);
      dirtyRef.current.fontSize =
        String(latestPropsRef.current.fontSize) !== reset || fieldHasPendingSave("fontSize");
      return;
    }
    const normalized = String(parsed);
    draftsRef.current.fontSize = normalized;
    setFontSize(normalized);
    if (parsed !== current) {
      dirtyRef.current.fontSize = true;
      saveChange({ fontSize: parsed });
    } else {
      dirtyRef.current.fontSize =
        String(latestPropsRef.current.fontSize) !== normalized || fieldHasPendingSave("fontSize");
    }
  };

  const commitAlpha = () => {
    const parsed = parseAlphaDraft(draftsRef.current.alpha);
    const current = pendingRef.current.backgroundAlpha;
    if (parsed === null) {
      const reset = String(current);
      draftsRef.current.alpha = reset;
      setAlpha(reset);
      dirtyRef.current.alpha =
        String(latestPropsRef.current.backgroundAlpha) !== reset || fieldHasPendingSave("backgroundAlpha");
      return;
    }
    const normalized = String(parsed);
    draftsRef.current.alpha = normalized;
    setAlpha(normalized);
    if (parsed !== current) {
      dirtyRef.current.alpha = true;
      saveChange({ backgroundAlpha: parsed });
    } else {
      dirtyRef.current.alpha =
        String(latestPropsRef.current.backgroundAlpha) !== normalized ||
        fieldHasPendingSave("backgroundAlpha");
    }
  };

  const commitFpsLimit = () => {
    const parsed = parseFpsLimitDraft(draftsRef.current.fpsLimit);
    const current = pendingRef.current.fpsLimit;
    if (parsed === null) {
      const reset = String(current);
      draftsRef.current.fpsLimit = reset;
      setFpsLimit(reset);
      dirtyRef.current.fpsLimit =
        String(latestPropsRef.current.fpsLimit) !== reset || fieldHasPendingSave("fpsLimit");
      return;
    }
    const normalized = String(parsed);
    draftsRef.current.fpsLimit = normalized;
    setFpsLimit(normalized);
    if (parsed !== current) {
      dirtyRef.current.fpsLimit = true;
      saveChange({ fpsLimit: parsed });
    } else {
      dirtyRef.current.fpsLimit =
        String(latestPropsRef.current.fpsLimit) !== normalized || fieldHasPendingSave("fpsLimit");
    }
  };

  const commitExtra = () => {
    if (draftsRef.current.extra !== pendingRef.current.extra) {
      dirtyRef.current.extra = true;
      saveChange({ extra: draftsRef.current.extra });
    } else {
      dirtyRef.current.extra =
        latestPropsRef.current.extra !== draftsRef.current.extra || fieldHasPendingSave("extra");
    }
  };

  return (
    <div className="space-y-5">
      <div className="flex items-start gap-4">
        <div className="min-w-0 flex-1">
          <div className="text-sm font-medium">{t("settings.mangohud.enable")}</div>
          <div className="mt-0.5 text-xs leading-relaxed text-muted">{t("settings.mangohud.enableHint")}</div>
        </div>
        <Toggle checked={settings.enabled} onChange={() => toggleBoolean("enabled")} label={t("settings.mangohud.enableToggle")} />
      </div>

      {installed === true && <p className="text-xs text-muted">{t("settings.mangohud.installFound")}</p>}
      {installed === false && (
        <p className="rounded-md border border-danger/30 bg-danger-soft px-3 py-2 text-xs leading-relaxed text-danger">
          {t("settings.mangohud.installMissing")}
        </p>
      )}

      <div className="space-y-2">
        <div className="text-sm font-medium">{t("settings.mangohud.presets.title")}</div>
        <div className="flex flex-wrap items-center gap-2">
          {PRESETS.map((preset) => (
            <Button
              key={preset.id}
              size="sm"
              variant={activePreset === preset.id ? "primary" : "secondary"}
              onClick={() => applyPreset(preset.metrics)}
            >
              {t(preset.label)}
            </Button>
          ))}
          {activePreset === "custom" && <span className="label-caps text-[11px] text-dim">{t("settings.mangohud.presets.custom")}</span>}
        </div>
        <p className="text-xs leading-relaxed text-muted">{t("settings.mangohud.presets.hint")}</p>
      </div>

      <div className="space-y-4">
        {GROUPS.map((group) => (
          <div key={group.title}>
            <h3 className="label-caps mb-2 text-xs text-dim">{t(group.title)}</h3>
            <div className="grid gap-x-6 gap-y-3 sm:grid-cols-2">
              {group.metrics.map((metric) => (
                <CheckRow
                  key={metric.key}
                  label={t(metric.label)}
                  hint={t(metric.hint)}
                  checked={settings[metric.key]}
                  onChange={() => toggleMetric(metric.key)}
                />
              ))}
            </div>
          </div>
        ))}
      </div>

      <div className="space-y-4 border-t border-line pt-4">
        <h3 className="label-caps text-xs text-dim">{t("settings.mangohud.appearance.title")}</h3>
        <div className="flex flex-wrap items-start gap-x-6 gap-y-4">
          <div className="min-w-40">
            <div className="mb-1.5 text-[13px] font-medium text-text">{t("settings.mangohud.appearance.position")}</div>
            <Select
              ariaLabel={t("settings.mangohud.appearance.position")}
              value={settings.position}
              onChange={(position) => saveChange({ position })}
              options={POSITIONS.map((position) => ({ value: position.value, label: t(position.label) }))}
            />
          </div>
          <Field label={t("settings.mangohud.appearance.fontSize")} hint={t("settings.mangohud.appearance.fontSizeHint")}>
            <Input
              type="number"
              min={10}
              max={48}
              step={1}
              value={fontSize}
              onChange={(e) => changeFontSize(e.target.value)}
              onBlur={commitFontSize}
              className="max-w-32"
            />
          </Field>
          <Field label={t("settings.mangohud.appearance.backgroundAlpha")} hint={t("settings.mangohud.appearance.backgroundAlphaHint")}>
            <Input
              type="number"
              min={0}
              max={1}
              step={0.05}
              value={alpha}
              onChange={(e) => changeAlpha(e.target.value)}
              onBlur={commitAlpha}
              className="max-w-32"
            />
          </Field>
        </div>
        <div className="grid gap-x-6 gap-y-3 sm:grid-cols-2">
          <CheckRow
            label={t("settings.mangohud.appearance.compact")}
            hint={t("settings.mangohud.appearance.compactHint")}
            checked={settings.compact}
            onChange={() => toggleBoolean("compact")}
          />
          <CheckRow
            label={t("settings.mangohud.appearance.horizontal")}
            hint={t("settings.mangohud.appearance.horizontalHint")}
            checked={settings.horizontal}
            onChange={() => toggleBoolean("horizontal")}
          />
          <CheckRow
            label={t("settings.mangohud.appearance.textOutline")}
            hint={t("settings.mangohud.appearance.textOutlineHint")}
            checked={settings.textOutline}
            onChange={() => toggleBoolean("textOutline")}
          />
        </div>
        <Field label={t("settings.mangohud.fpsLimit.label")} hint={t("settings.mangohud.fpsLimit.hint")}>
          <Input
            type="number"
            min={0}
            step={1}
            value={fpsLimit}
            onChange={(e) => changeFpsLimit(e.target.value)}
            onBlur={commitFpsLimit}
            className="max-w-32"
          />
        </Field>
      </div>

      <details className="rounded-md border border-line px-4 py-3">
        <summary className="cursor-pointer select-none text-sm font-medium">{t("settings.mangohud.advanced.title")}</summary>
        <div className="mt-3 space-y-2">
          <p className="text-xs leading-relaxed text-muted">{t("settings.mangohud.advanced.hint")}</p>
          <textarea
            value={extra}
            onChange={(e) => changeExtra(e.target.value)}
            onBlur={commitExtra}
            rows={4}
            placeholder={t("settings.mangohud.advanced.placeholder")}
            className="w-full resize-y rounded-md border border-line-strong bg-bg px-3 py-2 font-mono text-xs placeholder:text-dim focus:border-accent focus:outline-none"
          />
        </div>
      </details>
    </div>
  );
}
