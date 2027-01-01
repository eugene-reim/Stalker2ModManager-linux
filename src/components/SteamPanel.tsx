import { AlertTriangle } from "lucide-react";
import { Panel, Toggle } from "./ui";
import { t, type MessageKey } from "../i18n";
import type { Settings, SteamClientState } from "../types";

export type SteamSettingField = "steamAutoStartOffline" | "steamStartMinimized";

const TOGGLES: { field: SteamSettingField; label: MessageKey; desc: MessageKey }[] = [
  {
    field: "steamAutoStartOffline",
    label: "steam.toggle.autoOffline.label",
    desc: "steam.toggle.autoOffline.desc",
  },
  {
    field: "steamStartMinimized",
    label: "steam.toggle.minimized.label",
    desc: "steam.toggle.minimized.desc",
  },
];

export function SteamPanel({
  variant,
  client,
  settings,
  onToggle,
}: {
  variant: "setup" | "settings";
  client: SteamClientState;
  settings: Pick<Settings, SteamSettingField>;
  onToggle: (field: SteamSettingField, value: boolean) => void;
}) {
  const missing = client === "notFound";
  const warningTitle = missing ? "steam.missing.title" : "steam.warning.title";
  const warningBody = missing
    ? "steam.missing.body"
    : variant === "setup"
      ? "steam.warning.bodySetup"
      : "steam.warning.bodySettings";
  return (
    <div className="space-y-5">
      <div className="flex items-start gap-3 rounded-lg border border-accent/30 bg-accent-soft px-4 py-3">
        <AlertTriangle size={18} className="mt-0.5 shrink-0 text-accent" />
        <div className="min-w-0">
          <div className="type-ui-label-strong text-text-primary">{t(warningTitle)}</div>
          <p className="mt-1 type-ui-body text-text-secondary">{t(warningBody)}</p>
        </div>
      </div>
      <div className="space-y-5">
        {TOGGLES.map(({ field, label, desc }) => (
          <div key={field} className="flex items-center gap-6">
            <div className="min-w-0 flex-1">
              <div className="type-ui-label-strong">{t(label)}</div>
              <div className="mt-0.5 type-ui-caption text-text-secondary">
                {t(missing ? "steam.missing.toggleDisabled" : desc)}
              </div>
            </div>
            <Toggle
              label={t(label)}
              checked={settings[field]}
              disabled={missing}
              onChange={(value) => onToggle(field, value)}
            />
          </div>
        ))}
      </div>
      {missing && <p className="type-ui-caption text-text-secondary">{t("steam.missing.footer")}</p>}
      <Panel surface="inset" className="space-y-1.5 px-4! py-3.5!">
        <div className="type-ui-label-strong text-text-primary">{t("steam.instructions.title")}</div>
        <p className="type-ui-body text-text-secondary">{t("steam.instructions.text")}</p>
      </Panel>
    </div>
  );
}
