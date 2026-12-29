// Browser-only Dropdown fixture for initial-active cases not reachable through
// the dev preview data. Loaded dynamically by scripts/ui-regression.mjs.
import { createRoot, type Root } from "react-dom/client";
import { Dropdown, type DropdownItem } from "../src/components/Dropdown";

const roots = new Map<string, Root>();

export type DropdownFixtureMode = "unchecked" | "checked-disabled";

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

export function unmountDropdownFixture(id: string): void {
  const root = roots.get(id);
  if (!root) return;
  root.unmount();
  roots.delete(id);
  document.getElementById(id)?.remove();
}
