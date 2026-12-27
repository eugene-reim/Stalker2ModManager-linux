import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";

export interface MenuItem {
  /** Stable id, also used for `aria-activedescendant`. */
  key: string;
  label: string;
  icon?: ReactNode;
  /** Right-aligned node such as a lock or badge. */
  trailing?: ReactNode;
  /** Marks the current entry for `menuitemradio`/`listbox` semantics. */
  checked?: boolean;
  /** Explains why an item is disabled; shown as a tooltip. */
  hint?: string;
  disabled?: boolean;
  danger?: boolean;
  /** Draw a divider above this entry. */
  separated?: boolean;
  onSelect: () => void | Promise<void>;
}

/**
 * Popup menu anchored to a point or to a trigger's edge. Renders in a portal,
 * sizes itself to its content, clamps into the viewport, closes on
 * Escape/outside click/scroll/resize/blur and supports arrow-key navigation.
 */
export function Menu({
  x,
  y,
  align = "start",
  role = "menu",
  size = "md",
  minWidth,
  items,
  heading,
  ignore,
  returnFocus,
  onClose,
}: {
  /** Anchor point: the menu's left edge (`start`) or right edge (`end`). */
  x: number;
  y: number;
  align?: "start" | "end";
  role?: "menu" | "listbox";
  size?: "sm" | "md";
  minWidth?: number;
  items: MenuItem[];
  heading?: string;
  /** Trigger element; pointer events on it do not count as an outside click. */
  ignore?: HTMLElement | null;
  /** Element that receives focus again when the menu closes. */
  returnFocus?: HTMLElement | null;
  onClose: () => void;
}) {
  const menu = useRef<HTMLDivElement>(null);
  const id = useId();
  const classes =
    size === "sm"
      ? { container: "py-0.5 text-xs", row: "h-7 px-2 text-xs" }
      : { container: "py-1 text-sm", row: "h-8 px-2.5 text-sm" };
  const [position, setPosition] = useState<{ left: number; top: number } | null>(null);
  const enabled = items.flatMap((item, index) => (item.disabled ? [] : [index]));
  const [active, setActive] = useState<number | null>(enabled[0] ?? null);
  // The parent passes a fresh closure every render; keep the listeners stable.
  const close = useRef(onClose);
  close.current = onClose;

  // Size first (content-based), then place the menu before the first paint.
  useLayoutEffect(() => {
    const el = menu.current;
    if (!el) return;
    const box = el.getBoundingClientRect();
    const margin = 8;
    const aligned = align === "end" ? x - box.width : x;
    setPosition({
      left: Math.max(margin, Math.min(aligned, window.innerWidth - box.width - margin)),
      top: Math.max(margin, Math.min(y, window.innerHeight - box.height - margin)),
    });
  }, [x, y, align]);

  useEffect(() => {
    menu.current?.focus();
    const dismiss = () => close.current();
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target as Node;
      if (menu.current?.contains(target) || ignore?.contains(target)) return;
      dismiss();
    };
    const onScroll = (event: Event) => {
      if (!menu.current?.contains(event.target as Node)) dismiss();
    };
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape") return;
      // Keep Escape from also cancelling an outer mode such as list selection.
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
      returnFocus?.focus();
    };
  }, [ignore, returnFocus]);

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

  const optionRole = (item: MenuItem) => (role === "listbox" ? "option" : item.checked !== undefined ? "menuitemradio" : "menuitem");

  return createPortal(
    <div
      ref={menu}
      role={role}
      aria-label={heading}
      aria-activedescendant={active === null ? undefined : `${id}-${items[active].key}`}
      aria-multiselectable={role === "listbox" ? false : undefined}
      tabIndex={-1}
      onKeyDown={onKeyDown}
      // Inline because the global `:focus-visible` rule in styles.css is
      // unlayered and therefore outranks Tailwind's outline utilities.
      style={{ left: position?.left ?? 0, top: position?.top ?? 0, visibility: position ? "visible" : "hidden", minWidth, outline: "none" }}
      className={`fixed z-50 max-h-[calc(100vh-16px)] w-max max-w-[min(22rem,calc(100vw-16px))] overflow-y-auto rounded-md border border-line-strong bg-panel ${classes.container} shadow-2xl`}
    >
      {heading && (
        <div className="truncate px-3 pb-1 pt-1 font-display text-xs uppercase tracking-[0.06em] text-dim" title={heading}>
          {heading}
        </div>
      )}
      {items.map((item, index) => (
        <div key={item.key}>
          {item.separated && <div className="my-0.5 border-t border-line" />}
          <div
            id={`${id}-${item.key}`}
            role={optionRole(item)}
            aria-selected={role === "listbox" ? !!item.checked : undefined}
            aria-checked={role === "menu" && item.checked !== undefined ? item.checked : undefined}
            aria-disabled={item.disabled || undefined}
            title={item.disabled ? item.hint : undefined}
            onMouseEnter={() => !item.disabled && setActive(index)}
            onClick={() => select(item)}
            className={`mx-1 flex select-none items-center gap-2 rounded ${classes.row} ${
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
            {item.icon !== undefined && <span className="flex h-4 w-4 shrink-0 items-center justify-center opacity-80">{item.icon}</span>}
            <span className="min-w-0 flex-1 truncate">{item.label}</span>
            {item.trailing && <span className="shrink-0 text-dim">{item.trailing}</span>}
          </div>
        </div>
      ))}
    </div>,
    document.body,
  );
}
