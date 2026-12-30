// Browser-only Dropdown and MangoHudPanel fixtures for cases not reachable
// through the dev preview data. Loaded dynamically by scripts/ui-regression.mjs.
import { useEffect, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import { Dropdown, type DropdownItem } from "../src/components/Dropdown";
import { MangoHudPanel } from "../src/components/MangoHudPanel";
import type { MangoHudSettings } from "../src/types";

const roots = new Map<string, Root>();
const submenuFocusRoots = new Map<
  string,
  { root: Root; update: (variant: SubmenuFocusFixtureVariant) => void }
>();

export type DropdownFixtureMode = "unchecked" | "checked-disabled";
export type SubmenuFocusFixtureVariant = "remove-parent" | "rename-parent";
type SubmenuFocusFixtureState = "base" | SubmenuFocusFixtureVariant;

function fixtureItems(mode: DropdownFixtureMode): DropdownItem[] {
  if (mode === "checked-disabled") {
    return [
      { key: "alpha", label: "Alpha" },
      { key: "beta", label: "Beta", checked: true, disabled: true },
      { key: "gamma", label: "Gamma" },
    ];
  }
  return [
    { key: "alpha", label: "Alpha" },
    { key: "beta", label: "Beta" },
    { key: "gamma", label: "Gamma" },
  ];
}

export function mountDropdownFixture(mode: DropdownFixtureMode): string {
  const host = document.createElement("div");
  host.id = `dropdown-fixture-${mode}`;
  host.style.cssText =
    "position:fixed;left:8px;top:8px;z-index:1000;background:#121311;padding:4px;";
  document.body.appendChild(host);
  const root = createRoot(host);
  roots.set(host.id, root);
  root.render(
    <Dropdown
      role="listbox"
      label={`Fixture ${mode}`}
      items={fixtureItems(mode)}
      trigger={(triggerProps) => (
        <button {...triggerProps} type="button">
          Open fixture {mode}
        </button>
      )}
    />,
  );
  return host.id;
}

function submenuFocusItems(variant: SubmenuFocusFixtureState): DropdownItem[] {
  if (variant === "remove-parent") {
    return [
      { key: "other", label: "Other" },
      { key: "second", label: "Second" },
    ];
  }
  if (variant === "rename-parent") {
    return [
      {
        key: "renamed-parent",
        label: "Parent renamed",
        submenu: [{ key: "child", label: "Child action" }],
      },
      { key: "other", label: "Other" },
    ];
  }
  return [
    {
      key: "parent",
      label: "Parent",
      submenu: [{ key: "child", label: "Child action" }],
    },
    { key: "other", label: "Other" },
  ];
}

function SubmenuFocusFixture({
  register,
}: {
  register: (update: (variant: SubmenuFocusFixtureVariant) => void) => void;
}) {
  const [variant, setVariant] = useState<SubmenuFocusFixtureState>("base");
  useEffect(() => {
    register((next) => setVariant(next));
  }, [register]);
  return (
    <Dropdown
      role="menu"
      label="Submenu focus fixture"
      items={submenuFocusItems(variant)}
      trigger={(triggerProps) => (
        <button {...triggerProps} type="button">
          Open submenu focus fixture
        </button>
      )}
    />
  );
}

export function mountSubmenuFocusFixture(variant: SubmenuFocusFixtureVariant): string {
  const host = document.createElement("div");
  host.id = `submenu-focus-fixture-${variant}`;
  host.style.cssText =
    "position:fixed;left:8px;top:8px;z-index:1000;background:#121311;padding:4px;";
  document.body.appendChild(host);
  const root = createRoot(host);
  const controller = {
    root,
    update: (_next: SubmenuFocusFixtureVariant) => {},
  };
  submenuFocusRoots.set(host.id, controller);
  const register = (update: (variant: SubmenuFocusFixtureVariant) => void) => {
    controller.update = update;
  };
  root.render(<SubmenuFocusFixture register={register} />);
  return host.id;
}

export function updateSubmenuFocusFixture(id: string, variant: SubmenuFocusFixtureVariant): void {
  submenuFocusRoots.get(id)?.update(variant);
}

export function unmountSubmenuFocusFixture(id: string): void {
  const controller = submenuFocusRoots.get(id);
  if (!controller) return;
  controller.root.unmount();
  submenuFocusRoots.delete(id);
  document.getElementById(id)?.remove();
}

const OVERFLOW_ITEM_COUNT = 48;

function overflowItems(): DropdownItem[] {
  return [
    {
      key: "parent",
      label: "Parent with submenu",
      submenu: [{ key: "child", label: "Child action" }],
    },
    ...Array.from({ length: OVERFLOW_ITEM_COUNT }, (_, index) => ({
      key: `item-${index + 1}`,
      label: `Item ${index + 1}`,
    })),
  ];
}

export function mountOverflowMenuFixture(): string {
  const host = document.createElement("div");
  host.id = "overflow-menu-fixture";
  host.style.cssText =
    "position:fixed;left:8px;top:8px;z-index:1000;background:#121311;padding:4px;";
  document.body.appendChild(host);
  const root = createRoot(host);
  roots.set(host.id, root);
  root.render(
    <Dropdown
      role="menu"
      label="Overflow menu fixture"
      items={overflowItems()}
      trigger={(triggerProps) => (
        <button {...triggerProps} type="button">
          Open overflow menu fixture
        </button>
      )}
    />,
  );
  return host.id;
}

export function unmountDropdownFixture(id: string): void {
  const root = roots.get(id);
  if (!root) return;
  root.unmount();
  roots.delete(id);
  document.getElementById(id)?.remove();
}

// Test-local MangoHud baseline. Values intentionally differ from src/devMock.ts
// defaults (for example fontSize 10 instead of 24 and backgroundAlpha 0.9
// instead of 0.5) so tests can assert clear numeric changes without depending on
// preview-data drift.
const MANGO_HUD_FIXTURE_SETTINGS: MangoHudSettings = {
  enabled: false,
  fps: true,
  frameTiming: true,
  low1Percent: true,
  low01Percent: false,
  frameCount: false,
  refreshRate: false,
  gpuStats: true,
  gpuTemp: true,
  gpuJunctionTemp: false,
  gpuCoreClock: false,
  gpuMemClock: false,
  gpuPower: false,
  gpuFan: false,
  cpuStats: true,
  cpuTemp: false,
  cpuMhz: false,
  cpuPower: false,
  coreLoad: false,
  coreBars: false,
  vram: false,
  ram: false,
  swap: false,
  procmem: false,
  gpuName: false,
  vulkanDriver: false,
  wine: false,
  engineVersion: false,
  throttlingStatus: false,
  time: false,
  battery: false,
  resolution: false,
  position: "top-left",
  fontSize: 10,
  backgroundAlpha: 0.9,
  compact: false,
  horizontal: false,
  textOutline: false,
  fpsLimit: 0,
  extra: "",
};

export type MangoHudFixtureSaveStatus = "pending" | "resolved-true" | "resolved-false";

export interface MangoHudFixtureSaveCall {
  id: number;
  patch: Partial<MangoHudSettings>;
  status: MangoHudFixtureSaveStatus;
}

export interface MangoHudFixtureSnapshot {
  calls: MangoHudFixtureSaveCall[];
  settings: MangoHudSettings;
  activeCalls: number;
  maxConcurrent: number;
}

interface MangoHudFixtureController {
  root: Root | null;
  host: HTMLElement;
  settings: MangoHudSettings;
  calls: MangoHudFixtureSaveCall[];
  pending: Map<number, { call: MangoHudFixtureSaveCall; resolve: (saved: boolean) => void }>;
  activeCalls: number;
  maxConcurrent: number;
  nextSaveId: number;
  applyReactSettings: (next: MangoHudSettings) => void;
}

const mangoHudFixtures = new Map<string, MangoHudFixtureController>();
let nextMangoHudFixtureId = 1;

function syncMangoHudFixtureDataset(controller: MangoHudFixtureController): void {
  controller.host.dataset.saveCalls = String(controller.calls.length);
  controller.host.dataset.activeSaves = String(controller.activeCalls);
}

function MangoHudFixture({ controller }: { controller: MangoHudFixtureController }) {
  const [settings, setSettings] = useState(controller.settings);

  useEffect(() => {
    controller.applyReactSettings = (next) => setSettings(next);
    return () => {
      controller.applyReactSettings = () => {};
    };
  }, [controller]);

  return (
    <MangoHudPanel
      settings={settings}
      onSave={(patch) => {
        const saveId = controller.nextSaveId;
        controller.nextSaveId += 1;
        const call: MangoHudFixtureSaveCall = {
          id: saveId,
          patch: { ...patch },
          status: "pending",
        };
        controller.calls.push(call);
        controller.activeCalls += 1;
        controller.maxConcurrent = Math.max(controller.maxConcurrent, controller.activeCalls);
        syncMangoHudFixtureDataset(controller);
        return new Promise<boolean>((resolve) => {
          controller.pending.set(saveId, { call, resolve });
        });
      }}
    />
  );
}

export function mountMangoHudFixture(initial: Partial<MangoHudSettings> = {}): string {
  const id = `mango-hud-fixture-${nextMangoHudFixtureId}`;
  nextMangoHudFixtureId += 1;
  const host = document.createElement("div");
  host.id = id;
  host.dataset.mangoHudFixture = "true";
  host.style.cssText =
    "position:fixed;inset:8px;z-index:1000;overflow:auto;background:#121311;padding:8px;";
  document.body.appendChild(host);
  const controller: MangoHudFixtureController = {
    root: null,
    host,
    settings: { ...MANGO_HUD_FIXTURE_SETTINGS, ...initial },
    calls: [],
    pending: new Map(),
    activeCalls: 0,
    maxConcurrent: 0,
    nextSaveId: 0,
    applyReactSettings: () => {},
  };
  syncMangoHudFixtureDataset(controller);
  mangoHudFixtures.set(id, controller);
  controller.root = createRoot(host);
  controller.root.render(<MangoHudFixture controller={controller} />);
  return id;
}

export function resolveMangoHudSave(id: string, saveId: number, saved: boolean): void {
  const controller = mangoHudFixtures.get(id);
  if (!controller) throw new Error(`Unknown MangoHud fixture: ${id}`);
  const pending = controller.pending.get(saveId);
  if (!pending) throw new Error(`MangoHud fixture save ${saveId} is not pending in ${id}`);
  controller.pending.delete(saveId);
  pending.call.status = saved ? "resolved-true" : "resolved-false";
  controller.activeCalls -= 1;
  if (saved) {
    controller.settings = { ...controller.settings, ...pending.call.patch };
    controller.applyReactSettings(controller.settings);
  }
  syncMangoHudFixtureDataset(controller);
  pending.resolve(saved);
}

export function getMangoHudFixtureSnapshot(id: string): MangoHudFixtureSnapshot {
  const controller = mangoHudFixtures.get(id);
  if (!controller) throw new Error(`Unknown MangoHud fixture: ${id}`);
  return {
    calls: controller.calls.map((call) => ({ ...call, patch: { ...call.patch } })),
    settings: { ...controller.settings },
    activeCalls: controller.activeCalls,
    maxConcurrent: controller.maxConcurrent,
  };
}

export function unmountMangoHudFixture(id: string): void {
  const controller = mangoHudFixtures.get(id);
  if (!controller) return;
  mangoHudFixtures.delete(id);
  controller.root?.unmount();
  controller.host.remove();
}
