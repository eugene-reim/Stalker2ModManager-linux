import { useEffect, useState, type ReactNode } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Download, ExternalLink, FileArchive, FolderOpen, FolderSearch, KeyRound, LogOut, ShieldAlert } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { Button, Field, Input, Toggle, platformLabel } from "../components/ui";
import { VanillaDialog } from "../components/VanillaDialog";
import { AboutSection } from "../components/About";
import { Ue4ssSignatureWarning, installCustomUe4ss } from "../components/Ue4ssSignatureWarning";
import type { DetectedInstall, LutrisDiscovery, LutrisGame, Settings } from "../types";
import { LANGUAGES, t } from "../i18n";

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mt-8">
      <h2 className="label-caps mb-3 text-[15px] text-muted">{title}</h2>
      <div className="space-y-5 rounded-lg border border-line bg-panel px-5 py-5">{children}</div>
    </section>
  );
}

function Row({ label, desc, children }: { label: string; desc?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex items-center gap-6">
      <div className="min-w-0 flex-1">
        <div className="text-sm font-medium">{label}</div>
        {desc && <div className="mt-0.5 text-xs leading-relaxed text-muted">{desc}</div>}
      </div>
      {children}
    </div>
  );
}

const selectCls = "h-9 rounded-md border border-line-strong bg-bg pl-2.5 pr-8 text-sm text-text focus:border-accent focus:outline-none";

export function SettingsPage() {
  const { state, run, setState, toast } = useStore();
  const [key, setKey] = useState("");
  const [detected, setDetected] = useState<DetectedInstall[]>([]);
  const [args, setArgs] = useState(state?.settings.launchArgs ?? "");
  const [configDir, setConfigDir] = useState(state?.settings.configDir ?? "");
  const [port, setPort] = useState(String(state?.settings.mapPort ?? 27420));
  const [vanilla, setVanilla] = useState(false);
  const [lutrisGames, setLutrisGames] = useState<LutrisGame[]>([]);
  const [lutrisLoading, setLutrisLoading] = useState(false);
  const [lutrisError, setLutrisError] = useState<string | null>(null);
  const [manualLutrisId, setManualLutrisId] = useState(state?.settings.lutrisId != null ? String(state.settings.lutrisId) : "");

  const loadLutris = async () => {
    setLutrisLoading(true);
    try {
      const discovery = await api.detectLutrisGames(state?.settings.gamePath ?? null);
      setLutrisGames(discovery.games);
      setLutrisError(null);
      return discovery;
    } catch (e) {
      setLutrisGames([]);
      setLutrisError(String(e));
      return { games: [], matchedId: null } as LutrisDiscovery;
    } finally {
      setLutrisLoading(false);
    }
  };

  useEffect(() => {
    if (state?.isLinux && state.settings.launchMethod === "lutris") void loadLutris();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [state?.isLinux, state?.settings.launchMethod]);

  useEffect(() => {
    api.detectGames().then(setDetected).catch(() => {});
  }, []);

  if (!state) return null;
  const s = state.settings;
  const game = state.game;
  const customLibrary = !!s.libraryDir;

  const save = async (patch: Partial<Settings>) => {
    const next = await run(() => api.saveSettings({ ...s, ...patch }));
    if (next) setState(next);
    return next;
  };

  const browseGame = async () => {
    const dir = await open({ directory: true, title: t("Stalker-2-Spielordner wählen") });
    if (typeof dir === "string") {
      const next = await run(() => api.setGamePath(dir), { success: t("Spielordner geändert.") });
      if (next) setState(next);
    }
  };

  const detectLutris = async () => {
    const discovery = await loadLutris();
    const matchedId = discovery.matchedId;
    const matched = matchedId != null ? discovery.games.find((g) => g.id === matchedId) : undefined;
    if (matched) {
      const next = await save({ lutrisId: matched.id });
      if (next) toast("success", t("Lutris-Spiel „{name}“ ausgewählt.", { name: matched.name }));
    } else {
      toast("error", t("Kein Lutris-Eintrag für dieses Spiel gefunden. Wähle das passende Spiel aus der Liste."));
    }
  };

  const changeLibrary = async () => {
    const dir = await open({ directory: true, title: t("Mod-Bibliothek wählen") });
    if (typeof dir !== "string") return;
    const next = await run(() => api.setModLibrary(dir), {
      busy: t("Bibliothek wird verschoben …"),
      success: t("Bibliothek verschoben."),
    });
    if (next) setState(next);
  };

  const resetLibrary = async () => {
    const next = await run(() => api.setModLibrary(null), {
      busy: t("Bibliothek wird verschoben …"),
      success: t("Bibliothek verschoben."),
    });
    if (next) setState(next);
  };

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-3xl px-8 py-7 pb-16">
        <h1 className="font-display text-3xl font-semibold tracking-wide">{t("Einstellungen")}</h1>

        <Section title={t("Sprache")}>
          <Row label={t("Sprache der Oberfläche")} desc={t("„Automatisch“ folgt der Systemsprache.")}>
            <select className={selectCls} value={s.language} onChange={(e) => save({ language: e.target.value })} aria-label={t("Sprache")}>
              <option value="auto">{t("Automatisch")}</option>
              {LANGUAGES.map((l) => (
                <option key={l.id} value={l.id}>{l.label}</option>
              ))}
            </select>
          </Row>
        </Section>

        <Section title={t("Spiel")}>
          <Field label={t("Spielordner")}>
            <div className="flex gap-2">
              <Input readOnly value={game?.path ?? ""} className="font-mono text-xs" />
              <Button icon={<FolderSearch size={15} />} onClick={browseGame}>{t("Ändern")}</Button>
              <Button variant="ghost" icon={<FolderOpen size={15} />} onClick={() => run(() => api.openLocation("game"))} aria-label={t("Spielordner öffnen")} />
            </div>
          </Field>
          {detected.filter((d) => d.path.toLowerCase() !== game?.path.toLowerCase()).length > 0 && (
            <div className="text-xs text-muted">
              {t("Weitere Installationen:")}{" "}
              {detected
                .filter((d) => d.path.toLowerCase() !== game?.path.toLowerCase())
                .map((d) => (
                  <button
                    key={d.path}
                    className="mr-3 text-accent hover:underline"
                    onClick={async () => {
                      const next = await run(() => api.setGamePath(d.path, d.platform));
                      if (next) setState(next);
                    }}
                  >
                    {t(platformLabel[d.platform])} ({d.path})
                  </button>
                ))}
            </div>
          )}
          <Row label={t("Plattform")} desc={t("Bestimmt Startmethode und Konfigurationsordner.")}>
            <select className={selectCls} value={s.platform} onChange={(e) => save({ platform: e.target.value as Settings["platform"] })}>
              {Object.entries(platformLabel).map(([k, v]) => (
                <option key={k} value={k}>{k === "unknown" ? t("Automatisch") : t(v)}</option>
              ))}
            </select>
          </Row>
          {game && (
            <dl className="grid grid-cols-[150px_1fr] gap-x-3 gap-y-1.5 text-xs">
              <dt className="text-dim">{t("Mods-Ordner")}</dt>
              <dd className="font-mono text-muted">{game.modsDir}</dd>
              <dt className="text-dim">UE4SS</dt>
              <dd className="text-muted">{game.ue4ssInstalled ? t("installiert ({dir})", { dir: game.ue4ssModsDir }) : t("nicht installiert – Lua-Mods benötigen UE4SS")}</dd>
              {game.build && (
                <>
                  <dt className="text-dim">{t("Steam-Build")}</dt>
                  <dd className="font-mono text-muted">{game.build}</dd>
                </>
              )}
            </dl>
          )}
          <Field label={t("Konfigurationsordner (Engine.ini)")} hint={t("Leer lassen für automatisch: {dir}", { dir: game?.configDir ?? "–" })}>
            <div className="flex gap-2">
              <Input value={configDir} onChange={(e) => setConfigDir(e.target.value)} placeholder={t("Automatisch")} className="font-mono text-xs" />
              <Button disabled={configDir === (s.configDir ?? "")} onClick={() => save({ configDir: configDir.trim() || null })}>{t("Übernehmen")}</Button>
            </div>
          </Field>
        </Section>

        <Section title={t("Spielstart")}>
          <Row label={t("Startmethode")} desc={t("„Automatisch“ startet Steam-Versionen über Steam, andere direkt über die EXE.")}>
            <select
              className={selectCls}
              value={s.launchMethod}
              onChange={(e) => save({ launchMethod: e.target.value as Settings["launchMethod"] })}
            >
              <option value="auto">{t("Automatisch")}</option>
              <option value="steam">{t("Über Steam")}</option>
              <option value="direct">{t("Direkt (EXE)")}</option>
              {state.isLinux && <option value="lutris">{t("Über Lutris")}</option>}
            </select>
          </Row>
          {s.launchMethod === "lutris" && state.isLinux && (
            <>
              <Row
                label={t("Lutris-Spiel")}
                desc={t("Lutris startet das Spiel mit seiner eigenen Wine- und DXVK-Konfiguration.")}
              >
                <div className="flex items-center gap-2">
                  <select
                    className={selectCls}
                    value={s.lutrisId ?? ""}
                    onChange={(e) => save({ lutrisId: e.target.value ? Number(e.target.value) : null })}
                  >
                    <option value="">{t("Spiel auswählen …")}</option>
                    {s.lutrisId != null && !lutrisGames.some((g) => g.id === s.lutrisId) && (
                      <option value={s.lutrisId}>{t("Gespeicherte ID: {id}", { id: s.lutrisId })}</option>
                    )}
                    {lutrisGames.map((g) => (
                      <option key={g.id} value={g.id}>
                        {g.name}
                        {g.runner ? ` (${g.runner})` : ""}
                      </option>
                    ))}
                  </select>
                  <Button size="sm" disabled={lutrisLoading} onClick={detectLutris}>
                    {lutrisLoading ? t("Suche …") : t("Automatisch ermitteln")}
                  </Button>
                </div>
              </Row>
              {!lutrisLoading && lutrisGames.length === 0 && (
                <Field
                  label={t("Lutris-ID (manuell)")}
                  hint={
                    lutrisError ??
                    t(
                      "Lutris wurde nicht gefunden oder hat keine installierten Spiele. Installiere Lutris bzw. füge das Spiel dort hinzu.",
                    )
                  }
                >
                  <div className="flex gap-2">
                    <Input
                      value={manualLutrisId}
                      onChange={(e) => setManualLutrisId(e.target.value.replace(/\D/g, ""))}
                      inputMode="numeric"
                      className="w-32 font-mono text-xs"
                    />
                    <Button
                      disabled={!manualLutrisId || Number(manualLutrisId) === s.lutrisId}
                      onClick={() => save({ lutrisId: manualLutrisId ? Number(manualLutrisId) : null })}
                    >
                      {t("Übernehmen")}
                    </Button>
                  </div>
                </Field>
              )}
            </>
          )}
          {s.launchMethod === "lutris" && state.isLinux && (
            <Row
              label={t("Lutris-DLL-Overrides verwalten")}
              desc={t("Trägt für von S2MM eingesetzte DLLs „n,b“ in die Wine-DLL-Overrides des gewählten Lutris-Spiels ein. Vor der ersten Änderung wird die Lutris-Konfiguration gesichert; bestehende abweichende Werte bleiben unangetastet.")}
            >
              <Toggle
                label={t("Lutris-DLL-Overrides verwalten")}
                checked={s.manageLutrisOverrides}
                onChange={(v) => save({ manageLutrisOverrides: v })}
              />
            </Row>
          )}
          <Field
            label={t("Startparameter")}
            hint={
              s.launchMethod === "lutris"
                ? t("Lutris ignoriert Startparameter von S2MM. Trage sie stattdessen in den Spieloptionen von Lutris ein.")
                : t("Zum Beispiel -dx12 oder -nosplash.")
            }
          >
            <div className="flex gap-2">
              <Input
                value={args}
                onChange={(e) => setArgs(e.target.value)}
                disabled={s.launchMethod === "lutris"}
                className="font-mono text-xs"
              />
              <Button
                disabled={s.launchMethod === "lutris" || args === s.launchArgs}
                onClick={() => save({ launchArgs: args })}
              >
                {t("Übernehmen")}
              </Button>
            </div>
          </Field>
        </Section>

        <Section title={t("Installation")}>
          <Row
            label={t("Harte Links verwenden")}
            desc={t("Mods werden ohne Kopie in den Spielordner verlinkt (spart Platz und Zeit). Funktioniert nur auf demselben Laufwerk, sonst wird kopiert.")}
          >
            <Toggle label={t("Harte Links verwenden")} checked={s.useHardlinks} onChange={(v) => save({ useHardlinks: v })} />
          </Row>
          <Row
            label={t("Archivstruktur beibehalten (MO2-Stil)")}
            desc={t("Dateien behalten ihre Namen und Unterordner aus dem Archiv. Pak-Dateien werden nicht mehr umbenannt; die Reihenfolge ergibt sich aus den Originalnamen und der Mod-Priorität.")}
          >
            <Toggle
              label={t("Archivstruktur beibehalten")}
              checked={s.preserveStructure}
              onChange={(v) => save({ preserveStructure: v })}
            />
          </Row>
          {!s.preserveStructure && (
            <Row label={t("„_P“-Suffix für Paks erzwingen")} desc={t("Pak-Dateien ohne _P im Namen werden sonst eventuell von den Spieldateien überschrieben.")}>
              <Toggle label={t("_P-Suffix erzwingen")} checked={s.addPSuffix} onChange={(v) => save({ addPSuffix: v })} />
            </Row>
          )}
        </Section>

        <Section title={t("UE4SS & Werkzeuge")}>
          <Ue4ssSignatureWarning />
          <Row
            label={t("UE4SS")}
            desc={
              state.tools.ue4ss.modId
                ? t("Von S2MM verwaltet{v}. Ausschalten entfernt UE4SS beim nächsten „Anwenden“ wieder aus dem Spiel.", { v: state.tools.ue4ss.version ? ` · ${state.tools.ue4ss.version}` : "" })
                : state.tools.ue4ssInGame
                  ? t("Manuell installiertes UE4SS gefunden. Über „Installieren“ übernimmt S2MM die Verwaltung (die manuelle Version wird gesichert).")
                  : t("Lua-Scripting-Framework für Mods wie die Live-Karte. Wird bei Bedarf von GitHub geladen (inkl. Stalker-2-Konfiguration) – oder installiere ein eigenes UE4SS-Paket, z. B. von Nexus Mods.")
            }
          >
            <div className="flex items-center gap-3">
              <Button
                size="sm"
                icon={<Download size={14} />}
                onClick={async () => {
                  const next = await run(() => api.ue4ssInstall(), { busy: t("UE4SS wird heruntergeladen …"), success: t("UE4SS installiert – zum Aktivieren „Anwenden“ klicken.") });
                  if (next) setState(next);
                }}
              >
                {state.tools.ue4ss.modId ? t("common.action.refresh") : t("Installieren")}
              </Button>
              <Button
                size="sm"
                icon={<FileArchive size={14} />}
                title={t("Z. B. eine an Stalker 2 angepasste UE4SS-Version von Nexus Mods (zip/7z/rar).")}
                onClick={async () => {
                  const next = await installCustomUe4ss(run);
                  if (next) setState(next);
                }}
              >
                {t("Eigene Datei …")}
              </Button>
              {state.tools.ue4ss.modId && (
                <Toggle
                  label={t("UE4SS aktiv")}
                  checked={state.tools.ue4ss.enabled}
                  onChange={async (v) => {
                    const next = await run(() => api.setToolEnabled("ue4ss", v));
                    if (next) setState(next);
                  }}
                />
              )}
            </div>
          </Row>
          <Field label={t("Port der Live-Karte")} hint={t("Der Server lauscht nur auf 127.0.0.1 (nicht im Netzwerk erreichbar).")}>
            <div className="flex gap-2">
              <Input value={port} onChange={(e) => setPort(e.target.value.replace(/\D/g, ""))} inputMode="numeric" className="w-32 font-mono text-xs" />
              <Button
                disabled={!port || Number(port) === s.mapPort || Number(port) < 1024 || Number(port) > 65535}
                onClick={() => save({ mapPort: Number(port) })}
              >
                {t("Übernehmen")}
              </Button>
            </div>
          </Field>
        </Section>

        <Section title={t("Nexus Mods")}>
          {!state.nexusEnabled ? (
            <p className="text-[13px] leading-relaxed text-muted">
              {t("Die direkte Nexus-Anbindung (Login, „Mod Manager Download“, Update-Prüfung) ist in dieser Version noch deaktiviert, bis S2MM bei Nexus Mods als App registriert ist. Lade Mods im Browser herunter und ziehe die Archive einfach in S2MM – Nexus-IDs werden aus dem Dateinamen erkannt.")}
            </p>
          ) : (
            <>
              {state.nexusUser || s.nexusApiKey ? (
                <Row
                  label={state.nexusUser ? t("Verbunden als {name}", { name: state.nexusUser.name }) : t("API-Schlüssel hinterlegt")}
                  desc={state.nexusUser ? (state.nexusUser.isPremium ? t("Premium: Updates können direkt heruntergeladen werden.") : t("Kostenloses Konto: Downloads über „Mod Manager Download“ auf der Website.")) : t("Wird beim nächsten Zugriff geprüft.")}
                >
                  <Button
                    variant="ghost"
                    icon={<LogOut size={15} />}
                    onClick={async () => {
                      const next = await run(() => api.nexusLogout());
                      if (next) setState(next);
                    }}
                  >
                    {t("Abmelden")}
                  </Button>
                </Row>
              ) : (
                <Field
                  label={t("Persönlicher API-Schlüssel")}
                  hint={
                    <>
                      <button className="text-accent hover:underline" onClick={() => run(() => api.openUrl("https://www.nexusmods.com/users/myaccount?tab=api%20access"))}>
                        {t("Nexus → Konto → API-Zugriff")} <ExternalLink size={11} className="inline" />
                      </button>{" "}
                      {t("– dort ganz unten den persönlichen API-Schlüssel kopieren. Er wird nur lokal gespeichert.")}
                    </>
                  }
                >
                  <div className="flex gap-2">
                    <Input type="password" value={key} onChange={(e) => setKey(e.target.value)} placeholder={t("API-Schlüssel einfügen")} className="font-mono text-xs" />
                    <Button
                      variant="primary"
                      icon={<KeyRound size={15} />}
                      disabled={key.trim().length < 10}
                      onClick={async () => {
                        const next = await run(() => api.nexusLogin(key), { busy: t("Prüfe Schlüssel …") });
                        if (next) {
                          setState(next);
                          setKey("");
                          toast("success", t("Verbunden als {name}.", { name: next.nexusUser?.name ?? "" }));
                        }
                      }}
                    >
                      {t("Verbinden")}
                    </Button>
                  </div>
                </Field>
              )}
              <Row
                label={t("„Mod Manager Download“-Links öffnen")}
                desc={t("Registriert S2MM für nxm://-Links. Beim Ausschalten wird ein zuvor registrierter Manager (z. B. Vortex) wiederhergestellt.")}
              >
                <Toggle label={t("nxm-Links")} checked={s.nxmHandler} onChange={(v) => save({ nxmHandler: v })} />
              </Row>
              <Row label={t("Downloads automatisch installieren")}>
                <Toggle label={t("Automatisch installieren")} checked={s.autoInstallDownloads} onChange={(v) => save({ autoInstallDownloads: v })} />
              </Row>
              <Row label={t("Beim Start nach Updates suchen")}>
                <Toggle label={t("Updates beim Start")} checked={s.checkUpdatesOnStart} onChange={(v) => save({ checkUpdatesOnStart: v })} />
              </Row>
            </>
          )}
        </Section>

        <Section title={t("Daten")}>
          <Row label={t("Datenordner")} desc={<span className="font-mono break-all">{state.dataDir}</span>}>
            <Button variant="ghost" icon={<FolderOpen size={15} />} onClick={() => run(() => api.openLocation("data"))}>{t("common.action.open")}</Button>
          </Row>
          <Row
            label={t("Mod-Speicher")}
            desc={
              <span className="font-mono break-all">
                {state.libraryDir}
                {!customLibrary && <span className="text-dim"> · {t("Standard")}</span>}
              </span>
            }
          >
            <div className="flex items-center gap-2">
              <Button icon={<FolderSearch size={15} />} onClick={changeLibrary}>{t("Ändern")}</Button>
              <Button variant="ghost" icon={<FolderOpen size={15} />} onClick={() => run(() => api.openLocation("library"))}>{t("common.action.open")}</Button>
              {customLibrary && <Button variant="ghost" onClick={resetLibrary}>{t("Standard")}</Button>}
            </div>
          </Row>
          <p className="text-xs leading-relaxed text-dim">
            {t("Hier speichert S2MM die entpackten Mods, bevor sie ins Spiel übernommen werden. state.json, Downloads und Sicherungen bleiben im Datenordner.")}
          </p>
          <p className="text-xs leading-relaxed text-dim">
            {t("Portabler Modus: Lege eine leere Datei")} <code className="font-mono">portable.txt</code> {t("neben das S2MM-Programm (bzw. die AppImage) – dann werden alle Daten im Unterordner „S2MM-Data“ gespeichert. Die Portable-Version bringt diese Datei schon mit.")}
          </p>
        </Section>

        <Section title={t("Zurücksetzen")}>
          <Row
            label={t("Vanilla wiederherstellen")}
            desc={t("Entfernt alle {n} von S2MM platzierten Dateien, auf Wunsch auch UE4SS, Engine.ini-Tweaks und fremde Mods, und aktiviert das Profil „Vanilla“. Fremde Dateien werden gesichert, nicht gelöscht; deine Mod-Bibliothek bleibt erhalten.", { n: state.deployedFiles })}
          >
            <Button variant="danger" icon={<ShieldAlert size={15} />} onClick={() => setVanilla(true)}>
              {t("Vanilla herstellen")}
            </Button>
          </Row>
          {vanilla && <VanillaDialog onClose={() => setVanilla(false)} />}
        </Section>

        <Section title={t("Über S2MM")}>
          <AboutSection />
        </Section>
      </div>
    </div>
  );
}
