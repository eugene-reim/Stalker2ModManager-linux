import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ExternalLink, ScrollText } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { t, type MessageKey } from "../i18n";
import { Button, Modal, SubsectionTitle, TextButton } from "./ui";

export const REPO_URL = "https://github.com/eugene-reim/Stalker2ModManager-linux";

/** People and projects S2MM builds on. Names are not translated. */
const CREDITS: { name: string; url: string; what: MessageKey }[] = [
  { name: "UE4SS (RE-UE4SS)", url: "https://github.com/UE4SS-RE/RE-UE4SS", what: "about.credits.ue4ss" },
  {
    name: "Mod Configuration Menu (MCM)",
    url: "https://www.nexusmods.com/stalker2heartofchornobyl/search/?gsearch=Mod%20Configuration%20Menu",
    what: "about.credits.mcm",
  },
  { name: "uesave – trumank", url: "https://github.com/trumank/uesave-rs", what: "about.credits.uesave" },
  { name: "UnRAR – Alexander Roshal (RARLAB)", url: "https://www.rarlab.com/", what: "about.credits.unrar" },
  { name: "Tauri, React, Tailwind CSS, dnd-kit, Lucide", url: "https://tauri.app/", what: "about.credits.stack" },
  { name: "Inter, JetBrains Mono", url: "https://fonts.google.com/", what: "about.credits.fonts" },
  {
    name: "Definitive Mod Manager & CDUMM (Crimson Desert)",
    url: "https://github.com/faisalkindi/CrimsonDesert-UltimateModsManager",
    what: "about.credits.inspiration",
  },
];

export function AboutSection() {
  const { state, run } = useStore();
  const [notices, setNotices] = useState<string | null>(null);
  if (!state) return null;

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center gap-3 type-ui-body">
        <span className="type-mono-keycap-metadata text-text-secondary">S2MM v{state.appVersion}</span>
        <span className="text-text-tertiary">·</span>
        <span className="text-text-secondary">{t("about.license")}</span>
        <Button
          size="sm"
          variant="ghost"
          icon={<ExternalLink size={14} />}
          className="ml-auto"
          onClick={() => run(() => api.openUrl(REPO_URL))}
        >
          GitHub
        </Button>
        <Button size="sm" icon={<ScrollText size={14} />} onClick={async () => setNotices(await invoke<string>("third_party_notices"))}>
          {t("about.notices.title")}
        </Button>
      </div>

      <div>
        <SubsectionTitle>{t("about.credits.title")}</SubsectionTitle>
        <ul className="space-y-1.5 type-ui-body">
          {CREDITS.map((c) => (
            <li key={c.name}>
              <TextButton onClick={() => run(() => api.openUrl(c.url))}>{c.name}</TextButton>
              <span className="text-text-secondary"> – {t(c.what)}</span>
            </li>
          ))}
        </ul>
      </div>

      <p className="type-ui-caption text-text-tertiary">{t("about.disclaimer")}</p>

      {notices !== null && (
        <Modal title={t("about.notices.title")} onClose={() => setNotices(null)} width="max-w-4xl">
          <pre className="whitespace-pre-wrap break-words type-mono-code-path text-text-secondary">{notices}</pre>
        </Modal>
      )}
    </div>
  );
}
