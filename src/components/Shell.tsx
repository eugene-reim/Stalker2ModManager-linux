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
  Modal,
  NavItem,
  Overlay,
  platformLabel,
  profileName,
  TextButton,
} from "./ui";
import { confirmDialog } from "./ConfirmDialog";
import { Menu, type MenuItem } from "./Menu";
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
        { id: "tools", label: t("shell.nav.externalTools"), icon: Wrench },
      ],
    },
    { items: [{ id: "settings", label: t("shell.nav.settings"), icon: Settings }] },
  ];
  return (
    <nav className="pda-texture flex w-56 shrink-0 flex-col border-r border-line bg-panel">
      <div className="flex items-center gap-2.5 px-5 pb-6 pt-5 text-accent">
        <Logo />
        <div className="leading-none">
          <div className="font-display text-2xl font-bold tracking-wider text-text">S2MM</div>
          <div className="label-caps mt-1 text-[10.5px] text-dim">{t("shell.app.name")}</div>
        </div>
      </div>
      {groups.map((g, gi) => (
        <ul key={gi} className="mb-3 flex flex-col gap-0.5 px-3">
          {g.title && <li className="label-caps px-3 pb-1 pt-1 text-xs text-dim">{g.title}</li>}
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
                      <span className={`font-mono text-xs ${it.tone ?? "text-dim"}`}>{it.count}</span>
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
      <div className="mt-auto border-t border-line px-5 py-4 text-xs text-dim">
        {!state?.nexusEnabled ? null : state?.nexusUser ? (
          <div className="flex items-center gap-2">
            <span className="h-2 w-2 rounded-full bg-ok" />
            <span className="truncate text-muted">
              Nexus: {state.nexusUser.name}
              {state.nexusUser.isPremium && <span className="ml-1 text-accent">Premium</span>}
            </span>
          </div>
        ) : (
          <TextButton size="sm" className="flex items-center gap-2 text-dim hover:text-muted" onClick={() => setPage("settings")}>
            <span className="h-2 w-2 rounded-full bg-dim" />
            {t("shell.nexus.notConnected")}
          </TextButton>
        )}
        <div className="mt-2 font-mono text-xs">v{state?.appVersion}</div>
      </div>
    </nav>
  );
}

function ProfileMenu() {
  const { state, run, setState } = useStore();
  const trigger = useRef<HTMLDivElement>(null);
  const [anchor, setAnchor] = useState<{ x: number; y: number } | null>(null);
  const [dialog, setDialog] = useState<null | "new" | "rename">(null);
  const [name, setName] = useState("");
  const [copy, setCopy] = useState(true);
  if (!state) return null;
  const active = state.profiles.find((p) => p.id === state.activeProfile);

  const submit = async () => {
    if (!name.trim()) return;
    const s =
      dialog === "new" ? await run(() => api.createProfile(name, copy)) : await run(() => api.renameProfile(state.activeProfile, name));
    if (s) setState(s);
    setDialog(null);
  };

  const items: MenuItem[] = [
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

  const triggerButton = () => trigger.current?.querySelector<HTMLButtonElement>("button") ?? null;
  const openMenu = () => {
    const button = triggerButton();
    if (!button) return;
    const box = button.getBoundingClientRect();
    setAnchor({ x: box.left, y: box.bottom + 4 });
  };

  return (
    <div className="relative" ref={trigger}>
      <Button
        variant="secondary"
        onClick={openMenu}
        aria-haspopup="menu"
        aria-expanded={!!anchor}
      >
        <span className="label-caps text-xs text-dim">{t("shell.profile.title")}</span>
        <span className="max-w-40 truncate">{profileName(active?.id, active?.name)}</span>
        <ChevronDown size={15} className="text-dim" />
      </Button>
      {anchor && (
        <Menu
          x={anchor.x}
          y={anchor.y}
          size="md"
          items={items}
          ignore={trigger.current}
          returnFocus={triggerButton()}
          onClose={() => setAnchor(null)}
        />
      )}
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
            <label className="mt-3 flex items-center gap-2 text-sm text-muted">
              <Checkbox checked={copy} onChange={setCopy} label={t("shell.profile.copyMods")} />
              {t("shell.profile.copyMods")}
            </label>
          )}
        </Modal>
      )}
    </div>
  );
}

export function TopBar() {
  const { state, run, setState, setPage, refresh } = useStore();
  const runTrigger = useRef<HTMLSpanElement>(null);
  const runTriggerButton = () => runTrigger.current?.querySelector<HTMLButtonElement>("button") ?? null;
  const [runAnchor, setRunAnchor] = useState<{ x: number; y: number } | null>(null);
  if (!state) return null;
  const game = state.game;
  const runState = state.run;
  const owned = runState.kind === "owned";
  const external = runState.kind === "external";
  const launchIssue = state.launchIssue;

  const confirmConflicts = async () => {
    if (state.dllConflicts.length === 0) return true;
    const files = [...new Set(state.dllConflicts.map((c) => c.file.split("/").pop() ?? c.file))];
    return confirmDialog(t("shell.topbar.dllConflictConfirm", { files: files.join(", ") }), t("shell.topbar.dllConflictContinue"));
  };

  const start = async (toolId?: string) => {
    setRunAnchor(null);
    if (!toolId && launchIssue) return;
    if (!(await confirmConflicts())) return;
    const next = await run(() => (toolId ? api.runTool(toolId) : api.runGame()), {
      busy: toolId ? t("common.state.startingTool") : t("common.state.startingGame"),
    });
    if (next) setState(next);
    else await refresh();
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

  return (
    <header className="flex h-16 shrink-0 items-center gap-3 border-b border-line bg-panel/60 px-5">
      <ProfileMenu />
      {game && (
        <Button
          variant="ghost"
          size="sm"
          icon={<FolderOpen size={15} className="shrink-0 text-dim" />}
          onClick={() => run(() => api.openLocation("game"))}
          className="min-w-0 shrink! justify-start gap-2"
          title={t("shell.topbar.openGameFolder")}
        >
          <span className="min-w-0 truncate font-mono">{game.path}</span>
          <span className="shrink-0 rounded bg-raised px-1.5 py-0.5 text-xs text-dim">{t(platformLabel[game.platform])}</span>
        </Button>
      )}
      <div className="ml-auto flex shrink-0 items-center gap-2">
        {owned ? (
          <Button variant="danger" icon={<Square size={14} />} onClick={stop}>
            {t("shell.topbar.stop")}
          </Button>
        ) : (
          <div className="relative flex">
            <Button
              variant="primary"
              className="rounded-r-none"
              icon={<Play size={16} />}
              onClick={() => start()}
              disabled={!game?.valid || external || !!launchIssue}
              title={external ? t("shell.topbar.externalGame") : (launchIssue ?? undefined)}
            >
              {t("shell.topbar.run")}
            </Button>
            <span ref={runTrigger} className="flex">
              <IconButton
                type="button"
                size="md"
                label={t("shell.topbar.runMenu")}
                aria-haspopup="menu"
                aria-expanded={!!runAnchor}
                disabled={!game?.valid || external || (!!launchIssue && state.externalTools.length === 0)}
                onClick={() => {
                  const button = runTriggerButton();
                  if (!button) return;
                  const box = button.getBoundingClientRect();
                  setRunAnchor({ x: box.right, y: box.bottom + 4 });
                }}
                className="rounded-l-none border-l border-accent-ink/20 bg-accent! text-accent-ink! disabled:pointer-events-none"
              >
                <ChevronDown size={15} />
              </IconButton>
            </span>
            {runAnchor && (
              <Menu
                x={runAnchor.x}
                y={runAnchor.y}
                align="end"
                size="md"
                ignore={runTrigger.current}
                returnFocus={runTriggerButton()}
                items={[
                  {
                    key: "run",
                    label: t("shell.topbar.runGame"),
                    icon: <Play size={15} />,
                    disabled: !!launchIssue,
                    hint: launchIssue ?? undefined,
                    onSelect: () => start(),
                  },
                  ...state.externalTools.map((tool, index) => ({
                    key: tool.id,
                    label: tool.name,
                    icon: <Wrench size={15} />,
                    separated: index === 0,
                    onSelect: () => start(tool.id),
                  })),
                ]}
                onClose={() => setRunAnchor(null)}
              />
            )}
          </div>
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
            <span className="block truncate text-muted">{launchIssue}</span>
            <span>{t("settings.section.launch")}</span>
          </TextButton>
        )}
        {external && (
          <span className="max-w-56 text-right text-xs leading-tight text-dim" title={t("shell.topbar.externalGame")}>
            {t("shell.topbar.externalShort")}
          </span>
        )}
      </div>
    </header>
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
          className="toast-in pointer-events-auto flex items-start gap-3 rounded-lg border border-line-strong bg-raised px-4 py-3 shadow-xl"
        >
          <span className="mt-0.5">{icon[item.kind]}</span>
          <p className="flex-1 whitespace-pre-line text-sm leading-snug">{item.message}</p>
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
      <div className="flex items-center gap-3 rounded-lg border border-line-strong bg-raised px-5 py-4 shadow-2xl">
        <Loader2 size={20} className="animate-spin text-accent" />
        <span className="text-sm">{busy}</span>
      </div>
    </Overlay>
  );
}

export function DropOverlay({ active }: { active: boolean }) {
  if (!active) return null;
  return (
    <Overlay z={50} className="pointer-events-none p-10">
      <div className="flex h-full w-full flex-col items-center justify-center rounded-2xl border-2 border-dashed border-accent/70 bg-accent-soft">
        <Upload size={44} className="text-accent" />
        <p className="mt-4 font-display text-xl font-semibold tracking-wide">{t("shell.drop.title")}</p>
        <p className="mt-2 text-sm text-muted">{t("shell.drop.formats")}</p>
      </div>
    </Overlay>
  );
}
