import { useMemo, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { ImageOff } from "lucide-react";
import { api } from "../api";
import { useStore } from "../store";
import { Button, Checkbox, Modal, Panel, Radio, SectionTitle } from "../components/ui";
import type { GroupKind, ModOption, ModView, OptionGroup } from "../types";
import { t, type MessageKey } from "../i18n";

const kindHint: Record<GroupKind, MessageKey> = {
  exactlyOne: "options.group.exactlyOne",
  atMostOne: "options.group.atMostOne",
  atLeastOne: "options.group.atLeastOne",
  any: "options.group.any",
  all: "options.group.all",
};

function initialSelection(mod: ModView) {
  const sel: Record<string, string[]> = {};
  for (const g of mod.layout.groups) {
    const chosen = mod.selection[g.id];
    if (chosen) sel[g.id] = chosen;
    else {
      const d = g.options.filter((o) => o.defaultSelected).map((o) => o.id);
      sel[g.id] = d.length || !(g.kind === "exactlyOne" || g.kind === "atLeastOne") ? d : [g.options[0].id];
    }
    if (g.kind === "all") sel[g.id] = g.options.map((o) => o.id);
  }
  return sel;
}

function groupError(g: OptionGroup, chosen: string[]) {
  if (g.kind === "exactlyOne" && chosen.length !== 1) return t("options.error.exactlyOne");
  if (g.kind === "atLeastOne" && chosen.length < 1) return t("options.error.atLeastOne");
  if (g.kind === "atMostOne" && chosen.length > 1) return t("options.error.atMostOne");
  return null;
}

export function OptionsDialog({ modId, onClose }: { modId: string; onClose: () => void }) {
  const { state, run, setState } = useStore();
  const mod = state?.mods.find((m) => m.id === modId);
  const [sel, setSel] = useState<Record<string, string[]>>(() => (mod ? initialSelection(mod) : {}));
  const [focus, setFocus] = useState<ModOption | null>(null);

  const steps = useMemo(() => {
    const map = new Map<string, OptionGroup[]>();
    for (const g of mod?.layout.groups ?? []) {
      const k = g.step ?? "";
      map.set(k, [...(map.get(k) ?? []), g]);
    }
    return [...map.entries()];
  }, [mod]);

  if (!mod || !state) return null;
  const errors = mod.layout.groups.map((g) => groupError(g, sel[g.id] ?? [])).filter(Boolean);

  const toggle = (g: OptionGroup, o: ModOption) => {
    if (g.kind === "all") return;
    setSel((s) => {
      const cur = s[g.id] ?? [];
      const single = g.kind === "exactlyOne" || g.kind === "atMostOne";
      let next: string[];
      if (single) next = cur.includes(o.id) && g.kind === "atMostOne" ? [] : [o.id];
      else next = cur.includes(o.id) ? cur.filter((x) => x !== o.id) : [...cur, o.id];
      return { ...s, [g.id]: next };
    });
    setFocus(o);
  };

  const imageSrc = (o: ModOption | null) => {
    if (!o?.image) return null;
    const library = state.libraryDir.replace(/\\/g, "/").replace(/\/+$/, "");
    const rel = [mod.layout.root, o.image].filter(Boolean).join("/").replace(/\\/g, "/");
    return convertFileSrc(`${library}/${mod.id}/${rel}`);
  };
  const hasImages = mod.layout.groups.some((g) => g.options.some((o) => o.image));
  const preview =
    focus ?? mod.layout.groups.flatMap((g) => g.options.filter((o) => (sel[g.id] ?? []).includes(o.id))).find((o) => o.image) ?? null;

  const save = async () => {
    const s = await run(() => api.setSelection(mod.id, sel));
    if (s) {
      setState(s);
      onClose();
    }
  };

  return (
    <Modal
      title={
        <>
          {t("options.title")} <span className="text-accent">{mod.name}</span>
        </>
      }
      onClose={onClose}
      width={hasImages ? "max-w-5xl" : "max-w-2xl"}
      footer={
        <>
          {errors.length > 0 && <span className="mr-auto self-center type-ui-caption text-danger">{errors[0]}</span>}
          <Button variant="ghost" onClick={onClose}>
            {t("common.action.cancel")}
          </Button>
          <Button variant="primary" onClick={save} disabled={errors.length > 0}>
            {t("common.action.accept")}
          </Button>
        </>
      }
    >
      <div className={hasImages ? "grid grid-cols-[1fr_340px] gap-6" : ""}>
        <div className="space-y-6">
          <p className="type-ui-body text-text-secondary">
            {mod.layout.fomod ? t("options.hint.fomod") : t("options.hint.variants")} {t("options.hint.selection")}
          </p>
          {steps.map(([step, groups]) => (
            <div key={step} className="space-y-4">
              {step && (
                <SectionTitle as="h3" className="mb-0!">
                  {step}
                </SectionTitle>
              )}
              {groups.map((g) => {
                const single = g.kind === "exactlyOne" || g.kind === "atMostOne";
                return (
                  <Panel as="fieldset" surface="inset" key={g.id} className="p-3!">
                    <legend className="px-1.5">
                      <span className="type-ui-label-strong">{g.name}</span>
                      <span className="ml-2 type-ui-caption text-text-tertiary">{t(kindHint[g.kind])}</span>
                    </legend>
                    <div className="space-y-1">
                      {g.options.map((o) => {
                        const checked = (sel[g.id] ?? []).includes(o.id);
                        const descriptionId = o.description ? `option-${g.id}-${o.id}-description` : undefined;
                        const rowClass = `flex cursor-pointer items-start gap-3 rounded-md px-2.5 py-2 transition-colors ${
                          checked ? "bg-accent-soft" : "hover:bg-overlay-hover"
                        }`;
                        return single ? (
                          <label key={o.id} onMouseEnter={() => o.image && setFocus(o)} className={rowClass}>
                            <Radio
                              name={g.id}
                              value={o.id}
                              checked={checked}
                              disabled={g.kind === "all"}
                              onChange={() => toggle(g, o)}
                              onClick={() => {
                                if (checked && g.kind === "atMostOne") toggle(g, o);
                              }}
                              label={o.name}
                              aria-describedby={descriptionId}
                            />
                            <span className="min-w-0">
                              <span className="block type-ui-body">{o.name}</span>
                              {o.description && (
                                <span id={descriptionId} className="mt-0.5 block whitespace-pre-line type-ui-caption text-text-secondary">
                                  {o.description}
                                </span>
                              )}
                            </span>
                          </label>
                        ) : (
                          <div
                            key={o.id}
                            onMouseEnter={() => o.image && setFocus(o)}
                            onClick={() => toggle(g, o)}
                            className={rowClass}
                          >
                            <span className="mt-0.5 flex shrink-0">
                              <Checkbox
                                checked={checked}
                                disabled={g.kind === "all"}
                                onChange={() => toggle(g, o)}
                                label={o.name}
                                aria-describedby={descriptionId}
                              />
                            </span>
                            <span className="min-w-0">
                              <span className="block type-ui-body">{o.name}</span>
                              {o.description && (
                                <span id={descriptionId} className="mt-0.5 block whitespace-pre-line type-ui-caption text-text-secondary">
                                  {o.description}
                                </span>
                              )}
                            </span>
                          </div>
                        );
                      })}
                    </div>
                  </Panel>
                );
              })}
            </div>
          ))}
        </div>
        {hasImages && (
          <div className="sticky top-0 self-start">
            <Panel surface="canvas" className="flex aspect-video items-center justify-center overflow-hidden p-0!">
              {imageSrc(preview) ? (
                <img src={imageSrc(preview)!} alt={preview?.name ?? ""} className="h-full w-full object-contain" />
              ) : (
                <ImageOff size={28} className="text-text-tertiary" />
              )}
            </Panel>
            {preview && <p className="mt-2 type-ui-label-strong">{preview.name}</p>}
          </div>
        )}
      </div>
    </Modal>
  );
}
