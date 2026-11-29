import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";

export interface MenuItem {
  /** Stable id, also used for `aria-activedescendant`. */
  key: string;
  label: string;
  icon?: ReactNode;
  shortcut?: string;
  /** Explains why an item is disabled; shown as a tooltip. */
  hint?: string;
  disabled?: boolean;
  danger?: boolean;
  /** Draw a divider above this entry. */
  separated?: boolean;
  onSelect: () => void;
}

/**
 * Cursor-anchored context menu. Renders in a portal, clamps itself into the
 * viewport, closes on Escape/outside click/scroll/resize/blur and supports
 * arrow-key navigation for keyboard users.
 */
export function ContextMenu({
  x,
  y,
  items,
  heading,
  onClose,
}: {
  x: number;
  y: number;
  items: MenuItem[];
  heading?: string;
  onClose: () => void;
}) {
  const menu = useRef<HTMLDivElement>(null);
  const id = useId();
  const [position, setPosition] = useState({ left: x, top: y });
  const enabled = items.flatMap((item, index) => (item.disabled ? [] : [index]));
  const [active, setActive] = useState<number | null>(enabled[0] ?? null);
  // The parent passes a fresh closure every render; keep the listeners stable.
  const close = useRef(onClose);
  close.current = onClose;

  // Keep the whole menu inside the window before the first paint.
  useLayoutEffect(() => {
    const el = menu.current;
    if (!el) return;
    const box = el.getBoundingClientRect();
    const margin = 8;
    setPosition({
      left: Math.max(margin, Math.min(x, window.innerWidth - box.width - margin)),
      top: Math.max(margin, Math.min(y, window.innerHeight - box.height - margin)),
    });
  }, [x, y]);

  useEffect(() => {
    menu.current?.focus();
    const dismiss = () => close.current();
    const onPointerDown = (event: PointerEvent) => {
      if (!menu.current?.contains(event.target as Node)) dismiss();
    };
    const onScroll = (event: Event) => {
      if (!menu.current?.contains(event.target as Node)) dismiss();
    };
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape") return;
      // Keep Escape from also cancelling the list's selection mode.
      event.stopPropagation();
      dismiss();
    };
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("resize", dismiss);
    window.addEventListener("blur", dismiss);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("resize", dismiss);
      window.removeEventListener("blur", dismiss);
    };
  }, []);

  const select = (item: MenuItem) => {
    if (item.disabled) return;
    onClose();
    item.onSelect();
  };

  const step = (delta: number) => {
    if (!enabled.length) return;
    const current = active === null ? -1 : enabled.indexOf(active);
    const next = current < 0 ? (delta > 0 ? 0 : enabled.length - 1) : (current + delta + enabled.length) % enabled.length;
    setActive(enabled[next]);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    switch (event.key) {
      case "ArrowDown":
        event.preventDefault();
        step(1);
        break;
      case "ArrowUp":
        event.preventDefault();
        step(-1);
        break;
      case "Home":
        event.preventDefault();
        setActive(enabled[0] ?? null);
        break;
      case "End":
        event.preventDefault();
        setActive(enabled[enabled.length - 1] ?? null);
        break;
      case "Enter":
      case " ": {
        event.preventDefault();
        if (active !== null) select(items[active]);
        break;
      }
      case "Tab":
        onClose();
        break;
    }
  };

  return createPortal(
    <div
      ref={menu}
      role="menu"
      aria-label={heading}
      aria-activedescendant={active === null ? undefined : `${id}-${items[active].key}`}
      tabIndex={-1}
      onKeyDown={onKeyDown}
      // Inline because the global `:focus-visible` rule in styles.css is
      // unlayered and therefore outranks Tailwind's outline utilities.
      style={{ ...position, outline: "none" }}
      className="fixed z-50 max-h-[calc(100vh-16px)] min-w-[264px] max-w-[380px] overflow-y-auto rounded-md border border-line-strong bg-panel py-1 text-[13px] shadow-2xl"
    >
      {heading && (
        <div className="truncate px-3.5 pb-1.5 pt-1.5 font-display text-[11px] uppercase tracking-[0.08em] text-dim" title={heading}>
          {heading}
        </div>
      )}
      {items.map((item, index) => (
        <div key={item.key}>
          {item.separated && <div className="my-1 border-t border-line" />}
          <div
            id={`${id}-${item.key}`}
            role="menuitem"
            aria-disabled={item.disabled || undefined}
            title={item.disabled ? item.hint : undefined}
            onMouseEnter={() => !item.disabled && setActive(index)}
            onClick={() => select(item)}
            className={`mx-1 flex select-none items-center gap-2 rounded px-2.5 py-1.5 ${
              item.disabled
                ? "cursor-default text-dim"
                : item.danger
                  ? active === index
                    ? "cursor-pointer bg-danger-soft text-danger"
                    : "cursor-pointer text-danger"
                  : active === index
                    ? "cursor-pointer bg-hover text-text"
                    : "cursor-pointer text-text"
            }`}
          >
            <span className="flex h-4 w-4 shrink-0 items-center justify-center opacity-80">{item.icon}</span>
            <span className="flex-1 truncate">{item.label}</span>
            {item.shortcut && <span className="ml-3 shrink-0 font-mono text-[11px] text-dim">{item.shortcut}</span>}
          </div>
        </div>
      ))}
    </div>,
    document.body,
  );
}
