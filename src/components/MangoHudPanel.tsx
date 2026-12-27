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
    <div className="flex items-start gap-2.5">
      <div className="mt-0.5 shrink-0">
        <Checkbox checked={checked} onChange={onChange} label={label} />
      </div>
      <div className="min-w-0">
        <div className="text-[13px] font-medium leading-5">{label}</div>
        <div className="text-xs leading-relaxed text-muted">{hint}</div>
      </div>
    </div>
  );
}

export function MangoHudPanel({ settings, onSave }: { settings: MangoHudSettings; onSave: (next: MangoHudSettings) => Promise<void> }) {
  const [installed, setInstalled] = useState<boolean | null>(null);
  const [fontSize, setFontSize] = useState(String(settings.fontSize));
  const [alpha, setAlpha] = useState(String(settings.backgroundAlpha));
  const [fpsLimit, setFpsLimit] = useState(String(settings.fpsLimit));
  const [extra, setExtra] = useState(settings.extra);
  const pendingRef = useRef<MangoHudSettings>(settings);
  const queueRef = useRef<Promise<void>>(Promise.resolve());
  const pendingCountRef = useRef(0);
  const draftsRef = useRef({
    fontSize: String(settings.fontSize),
    alpha: String(settings.backgroundAlpha),
    fpsLimit: String(settings.fpsLimit),
    extra: settings.extra,
  });
  const previousPropsRef = useRef({
    fontSize: settings.fontSize,
    backgroundAlpha: settings.backgroundAlpha,
    fpsLimit: settings.fpsLimit,
    extra: settings.extra,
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
    if (pendingCountRef.current === 0) pendingRef.current = settings;
  }, [settings]);

  useEffect(() => {
    const next = String(settings.fontSize);
    if (draftsRef.current.fontSize === String(previousPropsRef.current.fontSize)) {
      draftsRef.current.fontSize = next;
      setFontSize(next);
    }
    previousPropsRef.current.fontSize = settings.fontSize;
  }, [settings.fontSize]);

  useEffect(() => {
    const next = String(settings.backgroundAlpha);
    if (draftsRef.current.alpha === String(previousPropsRef.current.backgroundAlpha)) {
      draftsRef.current.alpha = next;
      setAlpha(next);
    }
    previousPropsRef.current.backgroundAlpha = settings.backgroundAlpha;
  }, [settings.backgroundAlpha]);

  useEffect(() => {
    const next = String(settings.fpsLimit);
    if (draftsRef.current.fpsLimit === String(previousPropsRef.current.fpsLimit)) {
      draftsRef.current.fpsLimit = next;
      setFpsLimit(next);
    }
    previousPropsRef.current.fpsLimit = settings.fpsLimit;
  }, [settings.fpsLimit]);

  useEffect(() => {
    if (draftsRef.current.extra === previousPropsRef.current.extra) {
      draftsRef.current.extra = settings.extra;
      setExtra(settings.extra);
    }
    previousPropsRef.current.extra = settings.extra;
  }, [settings.extra]);

  const flushDrafts = (): Partial<MangoHudSettings> => {
    const patch: Partial<MangoHudSettings> = {};
    const current = pendingRef.current;
    const fontSizeText = draftsRef.current.fontSize.trim();
    const fontSizeValue = Number(fontSizeText);
    if (fontSizeText && Number.isFinite(fontSizeValue)) {
      const next = Math.min(48, Math.max(10, Math.round(fontSizeValue)));
      if (next !== current.fontSize) patch.fontSize = next;
    }
    const alphaText = draftsRef.current.alpha.trim();
    const alphaValue = Number(alphaText);
    if (alphaText && Number.isFinite(alphaValue)) {
      const next = Math.min(1, Math.max(0, alphaValue));
      if (next !== current.backgroundAlpha) patch.backgroundAlpha = next;
    }
    const fpsText = draftsRef.current.fpsLimit.trim();
    const fpsValue = Number(fpsText);
    if (fpsText && Number.isFinite(fpsValue) && Number.isInteger(fpsValue) && fpsValue >= 0) {
      if (fpsValue !== current.fpsLimit) patch.fpsLimit = fpsValue;
    }
    if (draftsRef.current.extra !== current.extra) patch.extra = draftsRef.current.extra;
    return patch;
  };

  const enqueueSave = (next: MangoHudSettings) => {
    pendingRef.current = next;
    pendingCountRef.current += 1;
    const task = queueRef.current.then(() => onSave(next));
    queueRef.current = task.then(
      () => {
        pendingCountRef.current -= 1;
      },
      () => {
        pendingCountRef.current -= 1;
      },
    );
  };

  const saveChange = (patch: Partial<MangoHudSettings>) => {
    const next: MangoHudSettings = { ...pendingRef.current, ...flushDrafts(), ...patch };
    enqueueSave(next);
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
    const patch: Partial<MangoHudSettings> = {};
    for (const key of METRIC_KEYS) patch[key] = metrics[key];
    saveChange(patch);
  };

  const activePreset = PRESETS.find((preset) => METRIC_KEYS.every((key) => settings[key] === preset.metrics[key]))?.id ?? "custom";

  const changeFontSize = (value: string) => {
    draftsRef.current.fontSize = value;
    setFontSize(value);
  };

  const changeAlpha = (value: string) => {
    draftsRef.current.alpha = value;
    setAlpha(value);
  };

  const changeFpsLimit = (value: string) => {
    draftsRef.current.fpsLimit = value;
    setFpsLimit(value);
  };

  const changeExtra = (value: string) => {
    draftsRef.current.extra = value;
    setExtra(value);
  };

  const commitFontSize = () => {
    const text = draftsRef.current.fontSize.trim();
    const parsed = Number(text);
    const current = pendingRef.current.fontSize;
    if (!text || !Number.isFinite(parsed)) {
      const reset = String(current);
      draftsRef.current.fontSize = reset;
      setFontSize(reset);
      return;
    }
    const next = Math.min(48, Math.max(10, Math.round(parsed)));
    const normalized = String(next);
    draftsRef.current.fontSize = normalized;
    setFontSize(normalized);
    if (next !== current) saveChange({ fontSize: next });
  };

  const commitAlpha = () => {
    const text = draftsRef.current.alpha.trim();
    const parsed = Number(text);
    const current = pendingRef.current.backgroundAlpha;
    if (!text || !Number.isFinite(parsed)) {
      const reset = String(current);
      draftsRef.current.alpha = reset;
      setAlpha(reset);
      return;
    }
    const next = Math.min(1, Math.max(0, parsed));
    const normalized = String(next);
    draftsRef.current.alpha = normalized;
    setAlpha(normalized);
    if (next !== current) saveChange({ backgroundAlpha: next });
  };

  const commitFpsLimit = () => {
    const text = draftsRef.current.fpsLimit.trim();
    const parsed = Number(text);
    const current = pendingRef.current.fpsLimit;
    if (!text || !Number.isFinite(parsed) || !Number.isInteger(parsed) || parsed < 0) {
      const reset = String(current);
      draftsRef.current.fpsLimit = reset;
      setFpsLimit(reset);
      return;
    }
    const normalized = String(parsed);
    draftsRef.current.fpsLimit = normalized;
    setFpsLimit(normalized);
    if (parsed !== current) saveChange({ fpsLimit: parsed });
  };

  const commitExtra = () => {
    if (draftsRef.current.extra !== pendingRef.current.extra) {
      saveChange({ extra: draftsRef.current.extra });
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
