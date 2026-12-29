// Browser-only Dropdown fixtures for cases not reachable through the dev
// preview data. Loaded dynamically by scripts/ui-regression.mjs.
import { useEffect, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import { Dropdown, type DropdownItem } from "../src/components/Dropdown";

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
