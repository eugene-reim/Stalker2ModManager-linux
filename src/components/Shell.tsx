import { useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  Download,
  FolderOpen,
  Info,
  Keyboard,
  Layers,
  ListChecks,
  Loader2,
  Play,
  Plus,
  Settings,
  SlidersHorizontal,
  Square,
  Swords,
  Pencil,
  Trash2,
  Upload,
  Wrench,
  X,
} from "lucide-react";
import { api } from "../api";
import { useStore, type Page } from "../store";
import {
  Button,
  Checkbox,
  IconButton,
  Input,
  LaunchTargetIcon,
  LaunchTargetTrigger,
  Modal,
  NavItem,
  Overlay,
  platformLabel,
  profileName,
  TextButton,
} from "./ui";
import { confirmDialog } from "./ConfirmDialog";
import { Dropdown, type DropdownItem } from "./Dropdown";
import { LaunchSettingsDialog } from "./LaunchSettingsDialog";
import { SteamDownloadsDialog, SteamOnlineDialog } from "./SteamDialogs";
import { buildLaunchTargets, resolveLaunchTarget, orderedMenuTargets, type LaunchTarget } from "./launch-targets.mjs";
import {
  steamLaunchStep,
  steamPreflightNeeded,
  type DownloadsSteamChoice,
  type OnlineSteamChoice,
} from "./steam-flow.mjs";
import type { SteamDownload, SteamLaunchChoice } from "../types";
import { t } from "../i18n";

export function Logo() {
  return (
    <svg viewBox="0 0 1024 1024" className="h-7 w-7" aria-hidden>
      <circle cx="512" cy="512" r="330" fill="none" stroke="currentColor" strokeWidth="64" />
      <circle cx="512" cy="512" r="74" fill="currentColor" />
      <path d="M512 512 L382 287 A260 260 0 0 1 642 287 Z" fill="currentColor" />
      <path d="M512 512 L772 512 A260 260 0 0 1 642 737 Z" fill="currentColor" />
      <path d="M512 512 L382 737 A260 260 0 0 1 252 512 Z" fill="currentColor" />
    </svg>
  );
}

export function Sidebar({ conflictCount }: { conflictCount: number }) {
  const { state, page, setPage, downloads } = useStore();
  const running = downloads.filter((d) => d.state === "running").length;
  type Item = { id: Page; label: string; icon: typeof Layers; count?: number; tone?: string };
  const groups: { title?: string; items: Item[] }[] = [
    {
      items: [
        { id: "mods", label: t("shell.nav.mods"), icon: Layers, count: state?.mods.length },
        { id: "conflicts", label: t("shell.nav.conflicts"), icon: Swords, count: conflictCount || undefined, tone: "text-accent" },
        {
          id: "overwrite",
          label: t("shell.nav.overwrite"),
          icon: FolderOpen,
          count: state?.overwrite.length || undefined,
          tone: "text-accent",
        },
        ...(state?.nexusEnabled
          ? [{ id: "downloads" as Page, label: t("shell.nav.downloads"), icon: Download, count: running || undefined, tone: "text-accent" }]
          : []),
      ],
    },
    {
      title: t("shell.nav.tools"),
      items: [
        { id: "mcm", label: t("shell.nav.modSettings"), icon: ListChecks },
        { id: "keybinds", label: t("shell.nav.keybinds"), icon: Keyboard },
        { id: "tweaks", label: t("shell.nav.tweaks"), icon: SlidersHorizontal },
      ],
    },
    { items: [{ id: "settings", label: t("shell.nav.settings"), icon: Settings }] },
  ];
  return (
    <nav className="pda-texture flex w-56 shrink-0 flex-col border-r border-border-subtle bg-surface">
      <div className="flex items-center gap-2.5 px-5 pb-6 pt-5 text-accent">
        <Logo />
        <div className="leading-none">
          <div className="type-ui-page-title text-text-primary">S2MM</div>
          <div className="mt-1 type-ui-caption text-text-tertiary">{t("shell.app.name")}</div>
        </div>
      </div>
      {groups.map((g, gi) => (
        <ul key={gi} className="mb-3 flex flex-col gap-0.5 px-3">
          {g.title && <li className="px-3 pb-1 pt-1 type-ui-caption text-text-tertiary">{g.title}</li>}
          {g.items.map((it) => {
            const active = page === it.id;
            const Icon = it.icon;
            return (
              <li key={it.id}>
                <NavItem
                  active={active}
                  onClick={() => setPage(it.id)}
                  icon={<Icon size={17} />}
                  trailing={
                    it.count !== undefined ? (
                      <span className={`type-mono-keycap-metadata ${it.tone ?? "text-text-secondary"}`}>{it.count}</span>
                    ) : undefined
                  }
                >
                  {it.label}
                </NavItem>
              </li>
            );
          })}
        </ul>
      ))}
      <div className="mt-auto border-t border-border-subtle px-5 py-4 type-ui-caption text-text-tertiary">
        {!state?.nexusEnabled ? null : state?.nexusUser ? (
          <div className="flex items-center gap-2">
            <span className="h-2 w-2 rounded-full bg-ok" />
            <span className="truncate text-text-secondary">
              Nexus: {state.nexusUser.name}
              {state.nexusUser.isPremium && <span className="ml-1 text-accent">Premium</span>}
            </span>
          </div>
        ) : (
          <TextButton
            size="sm"
            tone="dim"
            underline={false}
            className="flex items-center gap-2"
            onClick={() => setPage("settings")}
          >
            <span className="h-2 w-2 rounded-full bg-text-tertiary" />
            {t("shell.nexus.notConnected")}
          </TextButton>
        )}
        <div className="mt-2 type-mono-keycap-metadata">v{state?.appVersion}</div>
      </div>
    </nav>
  );
}

function ProfileMenu() {
  const { state, run, setState } = useStore();
  const [dialog, setDialog] = useState<null | "new" | "rename">(null);
  const [name, setName] = useState("");
  const [copy, setCopy] = useState(true);
  if (!state) return null;
  const active = state.profiles.find((p) => p.id === state.activeProfile);
  const copyModsLabel = t("shell.profile.copyMods");

  const submit = async () => {
    if (!name.trim()) return;
    const s =
      dialog === "new" ? await run(() => api.createProfile(name, copy)) : await run(() => api.renameProfile(state.activeProfile, name));
    if (s) setState(s);
    setDialog(null);
  };

  const items: DropdownItem[] = [
    ...state.profiles.map((profile) => ({
      key: profile.id,
      label: profileName(profile.id, profile.name),
      checked: profile.id === state.activeProfile,
      icon: <span className={`h-1.5 w-1.5 rounded-full ${profile.id === state.activeProfile ? "bg-accent" : "bg-transparent"}`} />,
      onSelect: async () => {
        const s = await run(() => api.switchProfile(profile.id));
        if (s) setState(s);
      },
    })),
    {
      key: "new",
      label: t("shell.profile.new"),
      icon: <Plus size={15} />,
      separated: true,
      onSelect: () => {
        setName("");
        setDialog("new");
      },
    },
    {
      key: "rename",
      label: t("common.action.rename"),
      icon: <Pencil size={15} />,
      onSelect: () => {
        setName(profileName(active?.id, active?.name));
        setDialog("rename");
      },
    },
    {
      key: "delete",
      label: t("shell.profile.delete"),
      icon: <Trash2 size={15} />,
      disabled: state.profiles.length < 2,
      onSelect: async () => {
        const ok = await confirmDialog(
          t("shell.profile.deleteConfirm", { name: profileName(active?.id, active?.name) }),
          t("common.action.delete"),
        );
        if (!ok) return;
        const s = await run(() => api.deleteProfile(state.activeProfile));
        if (s) setState(s);
      },
    },
  ];

  return (
    <div>
      <Dropdown
        role="menu"
        align="start"
        size="md"
        label={t("shell.profile.title")}
        items={items}
        trigger={(triggerProps) => (
          <Button variant="secondary" {...triggerProps} data-shell-menu="profile">
            <span className="type-ui-caption text-text-secondary">{t("shell.profile.title")}</span>
            <span className="max-w-40 truncate">{profileName(active?.id, active?.name)}</span>
            <ChevronDown size={15} className="text-text-tertiary" />
          </Button>
        )}
      />
      {dialog && (
        <Modal
          title={dialog === "new" ? t("shell.profile.new") : t("shell.profile.rename")}
          onClose={() => setDialog(null)}
          width="max-w-md"
          footer={
            <>
              <Button variant="ghost" onClick={() => setDialog(null)}>
                {t("common.action.cancel")}
              </Button>
              <Button variant="primary" onClick={submit} disabled={!name.trim()}>
                {dialog === "new" ? t("common.action.create") : t("common.action.save")}
              </Button>
            </>
          }
        >
          <Input
            autoFocus
            value={name}
            onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && submit()}
            placeholder={t("shell.profile.namePlaceholder")}
          />
          {dialog === "new" && (
            <span
              className="mt-3 flex cursor-pointer items-center gap-2 type-ui-body text-text-secondary"
              onClick={() => setCopy((value) => !value)}
            >
              <Checkbox checked={copy} onChange={setCopy} label={copyModsLabel} />
              <span>{copyModsLabel}</span>
            </span>
          )}
        </Modal>
      )}
    </div>
  );
}

export function TopBar() {
  const { state, run, setState, setPage, refresh } = useStore();
  const [selectedTarget, setSelectedTarget] = useState<string | null>("game");
  const [icons, setIcons] = useState<Record<string, string>>({});
  const [launchSettingsOpen, setLaunchSettingsOpen] = useState(false);
  const [steamDialog, setSteamDialog] = useState<
    | { kind: "online"; resolve: (choice: OnlineSteamChoice) => void }
    | { kind: "downloads"; downloads: SteamDownload[]; resolve: (choice: DownloadsSteamChoice) => void }
    | null
  >(null);
  const launchPending = useRef(false);
  const iconPaths = state
    ? `${state.settings.gameProfile?.exe ?? ""}|${state.externalTools
        .map((tool) => `${tool.id}:${tool.path}`)
        .join("|")}`
    : "";

  useEffect(() => {
    let cancelled = false;
    api.launchIcons()
      .then((next) => {
        if (!cancelled) setIcons(next);
      })
      .catch(() => {
        if (!cancelled) setIcons({});
      });
    return () => {
      cancelled = true;
    };
  }, [iconPaths]);

  useEffect(() => {
    if (!state) return;
    const targets = buildLaunchTargets(state, t("setup.gameName"));
    setSelectedTarget((current) => {
      if (targets.length === 0) return current === null ? current : null;
      if (current && targets.some((target) => target.id === current)) return current;
      return targets[0].id;
    });
  }, [state]);

  if (!state) return null;
  const game = state.game;
  const runState = state.run;
  const owned = runState.kind === "owned";
  const external = runState.kind === "external";
  const launchIssue = state.launchIssue;
  const targets = buildLaunchTargets(state, t("setup.gameName"));
  const activeTarget = resolveLaunchTarget(targets, selectedTarget);
  const menuTargets = orderedMenuTargets(targets, activeTarget?.id ?? selectedTarget);
  const selectorDisabled = !game?.valid || external;

  const confirmConflicts = async () => {
    if (state.dllConflicts.length === 0) return true;
    const files = [...new Set(state.dllConflicts.map((c) => c.file.split("/").pop() ?? c.file))];
    return confirmDialog(t("shell.topbar.dllConflictConfirm", { files: files.join(", ") }), t("shell.topbar.dllConflictContinue"));
  };

  const askSteamOnline = () =>
    new Promise<OnlineSteamChoice>((resolve) => {
      setSteamDialog({ kind: "online", resolve });
    });

  const askSteamDownloads = (downloads: SteamDownload[]) =>
    new Promise<DownloadsSteamChoice>((resolve) => {
      setSteamDialog({ kind: "downloads", downloads, resolve });
    });

  const finishSteamDialog = (online: OnlineSteamChoice, downloads: DownloadsSteamChoice) => {
    const dialog = steamDialog;
    if (!dialog) return;
    setSteamDialog(null);
    if (dialog.kind === "online") dialog.resolve(online);
    else dialog.resolve(downloads);
  };

  const askSteamChoice = async (): Promise<SteamLaunchChoice | null> => {
    if (!steamPreflightNeeded(state.game?.platform, state.settings.steamAutoStartOffline)) {
      return "auto";
    }
    const check = await run(() => api.steamLaunchCheck());
    if (!check) return null;
    let onlineChoice: OnlineSteamChoice | null = null;
    let downloadsChoice: DownloadsSteamChoice | null = null;
    for (;;) {
      const step = steamLaunchStep({
        platform: state.game?.platform,
        autoStartOffline: state.settings.steamAutoStartOffline,
        check,
        onlineChoice,
        downloadsChoice,
      });
      if (step.kind === "askOnline") {
        onlineChoice = await askSteamOnline();
        continue;
      }
      if (step.kind === "askDownloads") {
        downloadsChoice = await askSteamDownloads(check.downloads);
        continue;
      }
      if (step.kind === "cancel") return null;
      return step.choice;
    }
  };

  const start = async (target: LaunchTarget | null) => {
    if (!target || launchPending.current) return;
    if (target.kind === "game" && launchIssue) return;
    launchPending.current = true;
    try {
      if (!(await confirmConflicts())) return;
      let steamChoice: SteamLaunchChoice = "auto";
      if (target.kind === "game") {
        const choice = await askSteamChoice();
        if (!choice) return;
        steamChoice = choice;
      }
      const next = await run(
        () => (target.kind === "game" ? api.runGame(steamChoice) : api.runTool(target.id)),
        {
          busy: target.kind === "game" ? t("common.state.startingGame") : t("common.state.startingTool"),
        },
      );
      if (next) setState(next);
      else await refresh();
    } finally {
      launchPending.current = false;
    }
  };

  const stop = async () => {
    const label = runState.kind === "owned" ? runState.label : "Stalker 2";
    const toolRun = runState.kind === "owned" && runState.runKind === "tool";
    const confirmKey = toolRun ? "shell.topbar.stopConfirmTool" : "shell.topbar.stopConfirm";
    const warningKey = toolRun ? "shell.topbar.stopWarningTool" : "shell.topbar.stopWarning";
    const message = `${t(confirmKey, { label })}\n\n${t(warningKey)}`;
    if (!(await confirmDialog(message, t("shell.topbar.stop")))) return;
    const next = await run(() => api.stopRun(), { busy: t("common.state.stopping") });
    if (next) setState(next);
    else await refresh();
  };

  const menuItems: DropdownItem[] = [
    {
      key: "configure-launch",
      label: t("shell.topbar.configureLaunch"),
      icon: <Wrench size={15} />,
      onSelect: () => setLaunchSettingsOpen(true),
    },
    ...menuTargets.map((target, index) => ({
      key: `target:${target.id}`,
      label: target.label,
      icon: <LaunchTargetIcon src={icons[target.iconKey]} className="h-4! w-4!" />,
      checked: target.id === activeTarget?.id,
      separated: index === 0,
      onSelect: () => setSelectedTarget(target.id),
    })),
  ];

  return (
    <>
      <header className="flex h-16 shrink-0 items-center gap-3 border-b border-border-subtle bg-surface/60 px-5">
        <ProfileMenu />
        {game && (
          // Game path overrides Button's centered, shrink-0 and sm gap defaults explicitly.
          <Button
            variant="ghost"
            size="sm"
            icon={<FolderOpen size={15} className="shrink-0 text-text-tertiary" />}
            onClick={() => run(() => api.openLocation("game"))}
            className="min-w-0 shrink! justify-start! gap-2!"
            title={t("shell.topbar.openGameFolder")}
          >
            <span className="min-w-0 truncate type-mono-code-path">{game.path}</span>
            <span className="shrink-0 rounded-sm bg-elevated px-1.5 py-0.5 type-mono-keycap-metadata text-text-secondary">
              {t(platformLabel[game.platform])}
            </span>
          </Button>
        )}
        <div className="ml-auto flex shrink-0 items-center gap-2">
          {owned ? (
            <Button variant="danger" icon={<Square size={14} />} onClick={stop}>
              {t("shell.topbar.stop")}
            </Button>
          ) : (
            <>
              <Dropdown
                role="menu"
                align="end"
                size="md"
                label={t("shell.topbar.runMenu")}
                disabled={selectorDisabled}
                items={menuItems}
                trigger={(triggerProps) => (
                  <LaunchTargetTrigger
                    {...triggerProps}
                    aria-label={t("shell.topbar.runMenu")}
                    icon={activeTarget ? <LaunchTargetIcon src={icons[activeTarget.iconKey]} /> : undefined}
                    value={activeTarget ? activeTarget.label : t("shell.topbar.noTargets")}
                    disabled={selectorDisabled}
                    title={external ? t("shell.topbar.externalGame") : activeTarget?.label}
                  />
                )}
              />
              <Button
                variant="primary"
                icon={<Play size={16} />}
                onClick={() => start(activeTarget)}
                disabled={!activeTarget || !game?.valid || external || (activeTarget.kind === "game" && !!launchIssue)}
                title={
                  external
                    ? t("shell.topbar.externalGame")
                    : activeTarget?.kind === "game"
                      ? (launchIssue ?? undefined)
                      : undefined
                }
              >
                {t("shell.topbar.run")}
              </Button>
            </>
          )}
          {!owned && !external && launchIssue && (
            <TextButton
              size="sm"
              className="max-w-52 text-right"
              title={launchIssue}
              onClick={() => {
                setPage("settings");
                requestAnimationFrame(() => document.getElementById("launch-settings")?.scrollIntoView());
              }}
            >
              <span className="block truncate text-text-secondary">{launchIssue}</span>
              <span>{t("settings.section.launch")}</span>
            </TextButton>
          )}
          {external && (
            <span className="max-w-56 text-right type-ui-caption text-text-tertiary" title={t("shell.topbar.externalGame")}>
              {t("shell.topbar.externalShort")}
            </span>
          )}
        </div>
      </header>
      <LaunchSettingsDialog open={launchSettingsOpen} onClose={() => setLaunchSettingsOpen(false)} />
      {steamDialog?.kind === "online" && (
        <SteamOnlineDialog
          onCancel={() => finishSteamDialog("cancel", "cancel")}
          onContinueOnline={() => finishSteamDialog("continueOnline", "cancel")}
          onRestartOffline={() => finishSteamDialog("restartOffline", "confirm")}
        />
      )}
      {steamDialog?.kind === "downloads" && (
        <SteamDownloadsDialog
          downloads={steamDialog.downloads}
          onCancel={() => finishSteamDialog("cancel", "cancel")}
          onRestartOffline={() => finishSteamDialog("restartOffline", "confirm")}
        />
      )}
    </>
  );
}

export function Toasts() {
  const { toasts, dismissToast } = useStore();
  const icon = {
    info: <Info size={17} className="text-info" />,
    success: <CheckCircle2 size={17} className="text-ok" />,
    error: <AlertTriangle size={17} className="text-danger" />,
  };
  return (
    <div className="pointer-events-none fixed bottom-5 right-5 z-50 flex w-96 flex-col gap-2" aria-live="polite">
      {toasts.map((item) => (
        <div
          key={item.id}
          className="toast-in pointer-events-auto flex items-start gap-3 rounded-lg border border-border-overlay bg-overlay px-4 py-3 text-text-primary shadow-[0_var(--space-8)_var(--space-24)_var(--color-shadow),0_var(--space-2)_var(--space-4)_var(--color-shadow-soft)]"
        >
          <span className="mt-0.5">{icon[item.kind]}</span>
          <p className="flex-1 whitespace-pre-line type-ui-body">{item.message}</p>
          <IconButton label={t("common.action.close")} className="-mt-1" onClick={() => dismissToast(item.id)}>
            <X size={15} />
          </IconButton>
        </div>
      ))}
    </div>
  );
}

export function BusyOverlay() {
  const { busy } = useStore();
  const [show, setShow] = useState(false);
  useEffect(() => {
    if (!busy) return setShow(false);
    const timer = setTimeout(() => setShow(true), 150);
    return () => clearTimeout(timer);
  }, [busy]);
  if (!busy || !show) return null;
  return (
    <Overlay z={50}>
      <div className="flex items-center gap-3 rounded-xl border border-border-overlay bg-overlay px-5 py-4 text-text-primary shadow-[0_var(--space-16)_var(--space-40)_var(--color-shadow),0_var(--space-2)_var(--space-8)_var(--color-shadow-soft)]">
        <Loader2 size={20} className="animate-spin text-accent" />
        <span className="type-ui-body">{busy}</span>
      </div>
    </Overlay>
  );
}

export function DropOverlay({ active }: { active: boolean }) {
  if (!active) return null;
  return (
    <Overlay z={50} className="pointer-events-none p-10">
      <div className="flex h-full w-full flex-col items-center justify-center rounded-xl border-[length:var(--space-2)] border-dashed border-border-accent/70 bg-accent-soft">
        <Upload size={44} className="text-accent" />
        <p className="mt-4 type-ui-modal-title text-text-primary">{t("shell.drop.title")}</p>
        <p className="mt-2 type-ui-body text-text-secondary">{t("shell.drop.formats")}</p>
      </div>
    </Overlay>
  );
}
