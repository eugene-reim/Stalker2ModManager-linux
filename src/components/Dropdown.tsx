import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type MouseEvent as ReactMouseEvent,
  type ReactNode,
  type Ref,
} from "react";
import { createPortal } from "react-dom";
import {
  clampDropdownMinWidth,
  computeDropdownPosition,
  edgeActiveIndex,
  initialActiveIndex,
  nextActiveIndex,
  shouldRestoreFocus,
  typeaheadIndex,
  type DropdownAnchor,
  type DropdownDismissReason,
  type DropdownPosition,
} from "./dropdown-logic.mjs";

export type DropdownRole = "menu" | "listbox";
export type DropdownSize = "sm" | "md";
export type DropdownAlign = "start" | "end";
export type DropdownCloseReason = DropdownDismissReason;

export interface DropdownItem {
  /** Stable id, also used for keyboard activation tracking. */
  key: string;
  label: string;
  icon?: ReactNode;
  /** Right-aligned node such as a checkmark, lock or badge. */
  trailing?: ReactNode;
  /** Marks the current entry for `option`/`menuitemradio` semantics. */
  checked?: boolean;
  /** Explains why an item is disabled; shown as a tooltip. */
  hint?: string;
  disabled?: boolean;
  danger?: boolean;
  /** Draw a divider above this entry. */
  separated?: boolean;
  onSelect: () => void | Promise<void>;
}

export interface DropdownTriggerProps {
  ref: Ref<HTMLButtonElement>;
  id: string;
  onClick: (event: ReactMouseEvent<HTMLButtonElement>) => void;
  onKeyDown: (event: ReactKeyboardEvent<HTMLButtonElement>) => void;
  "aria-haspopup": DropdownRole;
  "aria-expanded": boolean;
  "aria-controls": string | undefined;
}

export interface OpenAtOptions {
  key?: string;
  align?: DropdownAlign;
  minWidth?: number;
  trigger?: HTMLElement | null;
  contextTrigger?: HTMLElement | null;
  returnFocus?: HTMLElement | null;
  keyboard?: boolean;
  /** Context menus keep secondary pointerdowns on their trigger for right-click toggling. */
  contextMenu?: boolean;
}

export interface DropdownMenuOptions {
  items: DropdownItem[];
  heading?: string;
  label?: string;
}

export interface UseDropdownOptions {
  role?: DropdownRole;
  size?: DropdownSize;
  align?: DropdownAlign;
  disabled?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** Resolves the container whose secondary pointerdowns keep this menu open for context toggling. */
  getContextTrigger?: (trigger: HTMLElement) => HTMLElement | null;
}

interface OpenState {
  seq: number;
  anchor: DropdownAnchor & { pointer?: boolean };
  trigger: HTMLElement | null;
  contextTrigger: HTMLElement | null;
  returnFocus: HTMLElement | null;
  align: DropdownAlign;
  minWidth?: number;
  keyboard: boolean;
  contextMenu: boolean;
  key: string | null;
}

/**
 * Shared dropdown controller: owns open state, trigger/keyboard/pointer
 * anchoring, outside dismissal, focus policy and ARIA ids. Callers render a
 * trigger with `triggerProps()` and the popup with `renderMenu()`, or open a
 * pointer-anchored menu with `openAt(x, y)`.
 */
export function useDropdown(options: UseDropdownOptions = {}) {
  const role = options.role ?? "menu";
  const size = options.size ?? "md";
  const alignOption = options.align ?? "start";
  const optionsRef = useRef(options);
  optionsRef.current = options;

  const rawId = useId();
  const baseId = rawId.replace(/[^a-zA-Z0-9_-]/g, "");
  const menuId = `${baseId}-menu`;
  const triggerRef = useCallback((_element: HTMLButtonElement | null) => {}, []);
  const openSeq = useRef(0);
  const [openState, setOpenState] = useState<OpenState | null>(null);
  const openStateRef = useRef<OpenState | null>(null);
  openStateRef.current = openState;

  const close = useCallback(
    (reason: DropdownCloseReason = "toggle") => {
      const state = openStateRef.current;
      if (!state) return;
      openStateRef.current = null;
      setOpenState(null);
      const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      const menuEl = document.getElementById(menuId);
      const focusInsideMenu = active !== null && (active === menuEl || !!menuEl?.contains(active));
      if (shouldRestoreFocus(reason)) {
        const target = state.returnFocus ?? state.trigger;
        if (target?.isConnected) target.focus({ preventScroll: true });
      } else if (reason === "toggle" && state.trigger?.isConnected) {
        if (focusInsideMenu || active === null || active === document.body) {
          state.trigger.focus({ preventScroll: true });
        }
      }
      optionsRef.current.onOpenChange?.(false);
    },
    [menuId],
  );

  const openWith = useCallback((state: Omit<OpenState, "seq">) => {
    if (optionsRef.current.disabled) return;
    const next: OpenState = { ...state, seq: ++openSeq.current };
    openStateRef.current = next;
    setOpenState(next);
    optionsRef.current.onOpenChange?.(true);
  }, []);

  const openFromElement = useCallback(
    (element: HTMLElement, opts: { keyboard: boolean; key: string | null }) => {
      if (optionsRef.current.disabled || !element.isConnected) return;
      const rect = element.getBoundingClientRect();
      const contextTrigger = optionsRef.current.getContextTrigger?.(element) ?? null;
      openWith({
        anchor: {
          left: rect.left,
          top: rect.top,
          right: rect.right,
          bottom: rect.bottom,
          width: rect.width,
          height: rect.height,
        },
        trigger: element,
        contextTrigger,
        returnFocus: element,
        align: optionsRef.current.align ?? "start",
        minWidth: rect.width,
        keyboard: opts.keyboard,
        contextMenu: false,
        key: opts.key,
      });
    },
    [openWith],
  );

  const openAt = useCallback(
    (x: number, y: number, opts: OpenAtOptions = {}) => {
      const active =
        document.activeElement instanceof HTMLElement && document.activeElement !== document.body
          ? document.activeElement
          : null;
      openWith({
        anchor: { left: x, top: y, right: x, bottom: y, width: 0, height: 0, pointer: true },
        trigger: opts.trigger ?? null,
        contextTrigger: opts.contextTrigger ?? null,
        returnFocus: opts.returnFocus ?? active,
        align: opts.align ?? optionsRef.current.align ?? "start",
        minWidth: opts.minWidth,
        keyboard: opts.keyboard ?? false,
        contextMenu: opts.contextMenu ?? false,
        key: opts.key ?? null,
      });
    },
    [openWith],
  );

  const triggerProps = useCallback(
    (key?: string): DropdownTriggerProps => {
      const triggerKey = key ?? null;
      const matchesOpen = openState !== null && (openState.key ?? null) === triggerKey;
      return {
        ref: triggerRef,
        id:
          triggerKey === null
            ? `${baseId}-trigger`
            : `${baseId}-trigger-${triggerKey.replace(/[^a-zA-Z0-9_-]/g, "-")}`,
        "aria-haspopup": role,
        "aria-expanded": matchesOpen,
        "aria-controls": matchesOpen ? menuId : undefined,
        onClick: (event) => {
          const element = event.currentTarget;
          const current = openStateRef.current;
          const sameTrigger =
            current !== null &&
            (current.key ?? null) === triggerKey &&
            (current.key !== null || current.trigger === element);
          if (sameTrigger) {
            close("toggle");
            return;
          }
          if (current) close("outside");
          openFromElement(element, { keyboard: event.detail === 0, key: triggerKey });
        },
        onKeyDown: (event) => {
          if (event.key === "Tab" && openStateRef.current) {
            close("tab");
            return;
          }
          if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
            event.preventDefault();
            const current = openStateRef.current;
            const sameTrigger =
              current !== null &&
              (current.key ?? null) === triggerKey &&
              (current.key !== null || current.trigger === event.currentTarget);
            if (sameTrigger) {
              close("toggle");
              return;
            }
            if (current) close("outside");
            openFromElement(event.currentTarget, { keyboard: true, key: triggerKey });
            return;
          }
          if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
          if (openStateRef.current) return;
          event.preventDefault();
          openFromElement(event.currentTarget, { keyboard: true, key: triggerKey });
        },
      };
    },
    [baseId, close, menuId, openFromElement, openState, role, triggerRef],
  );

  const renderMenu = (menu: DropdownMenuOptions): ReactNode => {
    if (!openState) return null;
    return (
      <DropdownSurface
        key={openState.seq}
        menuId={menuId}
        role={role}
        size={size}
        align={openState.align ?? alignOption}
        items={menu.items}
        heading={menu.heading}
        label={menu.label}
        anchor={openState.anchor}
        trigger={openState.trigger}
        contextTrigger={openState.contextTrigger}
        returnFocus={openState.returnFocus}
        minWidth={openState.minWidth}
        initialKeyboard={openState.keyboard}
        contextMenu={openState.contextMenu}
        onClose={close}
      />
    );
  };

  return {
    open: openState !== null,
    openKey: openState?.key ?? null,
    menuId,
    triggerProps,
    openAt,
    close,
    renderMenu,
  };
}

export interface DropdownProps {
  items: DropdownItem[];
  trigger: (props: DropdownTriggerProps) => ReactNode;
  role?: DropdownRole;
  size?: DropdownSize;
  align?: DropdownAlign;
  heading?: string;
  label?: string;
  disabled?: boolean;
  onOpenChange?: (open: boolean) => void;
}

/**
 * Shared dropdown behavior with a render-prop trigger. `role="listbox"` is the
 * Select/listbox surface; `role="menu"` is the action/context menu surface.
 */
export function Dropdown({
  items,
  trigger,
  role = "menu",
  size = "md",
  align = "start",
  heading,
  label,
  disabled,
  onOpenChange,
}: DropdownProps) {
  const dropdown = useDropdown({ role, size, align, disabled, onOpenChange });
  return (
    <>
      {trigger(dropdown.triggerProps())}
      {dropdown.renderMenu({ items, heading, label })}
    </>
  );
}

interface DropdownSurfaceProps {
  menuId: string;
  role: DropdownRole;
  size: DropdownSize;
  align: DropdownAlign;
  items: DropdownItem[];
  heading?: string;
  label?: string;
  anchor: DropdownAnchor & { pointer?: boolean };
  trigger: HTMLElement | null;
  contextTrigger: HTMLElement | null;
  returnFocus: HTMLElement | null;
  minWidth?: number;
  initialKeyboard: boolean;
  contextMenu: boolean;
  onClose: (reason: DropdownCloseReason) => void;
}

const TYPEAHEAD_RESET_MS = 500;

function itemRole(role: DropdownRole, item: DropdownItem): "option" | "menuitem" | "menuitemradio" {
  if (role === "listbox") return "option";
  return item.checked !== undefined ? "menuitemradio" : "menuitem";
}

function DropdownSurface({
  menuId,
  role,
  size,
  align,
  items,
  heading,
  label,
  anchor,
  trigger,
  contextTrigger,
  returnFocus,
  minWidth,
  initialKeyboard,
  contextMenu,
  onClose,
}: DropdownSurfaceProps) {
  const menuRef = useRef<HTMLDivElement>(null);
  const [active, setActive] = useState<number | null>(() => initialActiveIndex(items));
  const [keyboard, setKeyboard] = useState(initialKeyboard);
  const [position, setPosition] = useState<DropdownPosition | null>(null);
  const typeaheadRef = useRef<{ query: string; timer: number | null }>({ query: "", timer: null });
  const clampedMinWidth = minWidth === undefined ? undefined : clampDropdownMinWidth(minWidth, window.innerWidth);

  useLayoutEffect(() => {
    const el = menuRef.current;
    if (!el) return;
    const box = el.getBoundingClientRect();
    const contentHeight = el.scrollHeight + (el.offsetHeight - el.clientHeight);
    const next = computeDropdownPosition({
      anchor,
      menuHeight: contentHeight,
      menuWidth: box.width,
      viewport: { width: window.innerWidth, height: window.innerHeight },
      align,
      margin: 8,
      offset: anchor.pointer ? 0 : 4,
    });
    setPosition((prev) =>
      prev &&
      prev.left === next.left &&
      prev.top === next.top &&
      prev.maxHeight === next.maxHeight &&
      prev.placement === next.placement
        ? prev
        : next,
    );
  }, [anchor, align, heading, items, size]);

  useLayoutEffect(() => {
    if (active === null) return;
    const node = document.getElementById(`${menuId}-item-${active}`);
    node?.scrollIntoView({ block: "nearest" });
  }, [active, menuId]);

  useEffect(() => {
    const menuEl = menuRef.current;
    menuEl?.focus({ preventScroll: true });
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target;
      if (!(target instanceof Node)) return;
      if (menuEl?.contains(target)) return;
      if (trigger?.contains(target) && (!contextMenu || event.button === 2)) return;
      if (contextTrigger?.contains(target) && event.button === 2) return;
      onClose("outside");
    };
    const onScroll = (event: Event) => {
      const target = event.target;
      if (target instanceof Node && menuEl?.contains(target)) return;
      onClose("scroll");
    };
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      event.preventDefault();
      onClose("escape");
    };
    const onResize = () => onClose("resize");
    const onBlur = () => onClose("blur");
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("resize", onResize);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("blur", onBlur);
    };
  }, [contextMenu, contextTrigger, onClose, trigger]);

  useEffect(
    () => () => {
      if (typeaheadRef.current.timer !== null) window.clearTimeout(typeaheadRef.current.timer);
    },
    [],
  );

  const selectIndex = (index: number) => {
    const item = items[index];
    if (!item || item.disabled) return;
    onClose("select");
    void item.onSelect();
  };

  const handleKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    switch (event.key) {
      case "ArrowDown":
        event.preventDefault();
        event.stopPropagation();
        setActive((current) => nextActiveIndex(items, current, 1));
        setKeyboard(true);
        return;
      case "ArrowUp":
        event.preventDefault();
        event.stopPropagation();
        setActive((current) => nextActiveIndex(items, current, -1));
        setKeyboard(true);
        return;
      case "Home":
        event.preventDefault();
        event.stopPropagation();
        setActive(edgeActiveIndex(items, false));
        setKeyboard(true);
        return;
      case "End":
        event.preventDefault();
        event.stopPropagation();
        setActive(edgeActiveIndex(items, true));
        setKeyboard(true);
        return;
      case "Enter":
      case " ":
      case "Spacebar": {
        event.preventDefault();
        event.stopPropagation();
        if (active !== null) selectIndex(active);
        return;
      }
      case "Tab": {
        event.preventDefault();
        event.stopPropagation();
        const target = findAdjacentFocusable(trigger ?? returnFocus, event.shiftKey, menuRef.current);
        onClose("tab");
        if (target) target.focus();
        else if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
        return;
      }
      default:
        break;
    }
    if (event.key.length === 1 && !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault();
      event.stopPropagation();
      if (typeaheadRef.current.timer !== null) window.clearTimeout(typeaheadRef.current.timer);
      typeaheadRef.current.query += event.key;
      typeaheadRef.current.timer = window.setTimeout(() => {
        typeaheadRef.current.query = "";
        typeaheadRef.current.timer = null;
      }, TYPEAHEAD_RESET_MS);
      const next = typeaheadIndex(items, typeaheadRef.current.query, active);
      if (next !== null) {
        setActive(next);
        setKeyboard(true);
      }
    }
  };

  const rowSize = size === "sm" ? "h-7 px-2 text-xs" : "h-9 px-2.5 text-sm";
  const headingClass =
    size === "sm"
      ? "truncate px-2 pb-1 pt-0.5 font-display text-xs uppercase tracking-[0.06em] text-text-secondary"
      : "truncate px-2.5 pb-1 pt-1 font-display text-xs uppercase tracking-[0.06em] text-text-secondary";

  return createPortal(
    <div
      ref={menuRef}
      id={menuId}
      role={role}
      aria-label={heading ?? label}
      aria-activedescendant={active !== null && items[active] ? `${menuId}-item-${active}` : undefined}
      aria-multiselectable={role === "listbox" ? false : undefined}
      tabIndex={-1}
      onKeyDown={handleKeyDown}
      data-placement={position?.placement}
      style={{
        left: position?.left ?? 0,
        top: position?.top ?? 0,
        minWidth: clampedMinWidth,
        maxHeight: position?.maxHeight,
        visibility: position ? "visible" : "hidden",
        outline: "none",
      }}
      className="dropdown-menu fixed z-50 max-h-[calc(100vh-16px)] w-max max-w-[min(352px,calc(100vw-16px))] overflow-y-auto rounded-lg border border-border-overlay bg-overlay p-1 text-text-primary shadow-[0_8px_24px_var(--color-shadow),0_2px_4px_var(--color-shadow-soft)]"
    >
      {heading && (
        <div className={headingClass} title={heading}>
          {heading}
        </div>
      )}
      {items.map((item, index) => {
        const isActive = active === index;
        const selected = !!item.checked;
        const rowClass = [
          "flex w-full select-none items-center gap-2 rounded-md text-left",
          rowSize,
          item.disabled
            ? "cursor-default text-text-disabled"
            : item.danger
              ? isActive
                ? "cursor-pointer bg-danger-soft text-danger"
                : "cursor-pointer text-danger hover:bg-danger-soft"
              : selected
                ? "cursor-pointer bg-accent-soft text-text-primary"
                : isActive
                  ? "cursor-pointer bg-overlay-hover text-text-primary"
                  : "cursor-pointer text-text-primary hover:bg-overlay-hover",
          !item.disabled && keyboard && isActive
            ? "shadow-[inset_0_0_0_2px_var(--color-focus-ring)]"
            : "",
        ]
          .filter(Boolean)
          .join(" ");
        return (
          <div key={item.key}>
            {item.separated && <div role="separator" className="my-0.5 border-t border-border-subtle" />}
            <div
              id={`${menuId}-item-${index}`}
              role={itemRole(role, item)}
              aria-selected={role === "listbox" ? selected : undefined}
              aria-checked={role === "menu" && item.checked !== undefined ? item.checked : undefined}
              aria-disabled={item.disabled || undefined}
              title={item.disabled ? item.hint : undefined}
              onMouseDown={(event) => event.preventDefault()}
              onMouseEnter={() => {
                if (item.disabled) return;
                setActive(index);
                setKeyboard(false);
              }}
              onClick={() => selectIndex(index)}
              className={rowClass}
            >
              {item.icon !== undefined && (
                <span className="flex h-4 w-4 shrink-0 items-center justify-center opacity-80">{item.icon}</span>
              )}
              <span className="min-w-0 flex-1 truncate">{item.label}</span>
              {item.trailing && <span className="shrink-0 text-text-secondary">{item.trailing}</span>}
            </div>
          </div>
        );
      })}
    </div>,
    document.body,
  );
}

const FOCUSABLE_SELECTOR = [
  "a[href]",
  "button:not([disabled])",
  "input:not([disabled]):not([type='hidden'])",
  "select:not([disabled])",
  "textarea:not([disabled])",
  "[tabindex]:not([tabindex='-1'])",
].join(",");

function isVisibleElement(element: HTMLElement): boolean {
  if (element.hasAttribute("hidden")) return false;
  const rect = element.getBoundingClientRect();
  if (rect.width === 0 && rect.height === 0) return false;
  const style = window.getComputedStyle(element);
  return style.display !== "none" && style.visibility !== "hidden";
}

function findAdjacentFocusable(
  reference: HTMLElement | null,
  backward: boolean,
  menu: HTMLElement | null,
): HTMLElement | null {
  const elements = Array.from(document.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter(
    (el) =>
      !el.hasAttribute("disabled") &&
      !el.closest("[inert]") &&
      !menu?.contains(el) &&
      isVisibleElement(el),
  );
  if (!reference || !reference.isConnected) return null;
  const index = elements.indexOf(reference);
  if (index !== -1) return backward ? (elements[index - 1] ?? null) : (elements[index + 1] ?? null);
  for (const el of elements) {
    const relation = reference.compareDocumentPosition(el);
    if (backward ? relation & Node.DOCUMENT_POSITION_PRECEDING : relation & Node.DOCUMENT_POSITION_FOLLOWING) {
      return el;
    }
  }
  return backward ? (elements[elements.length - 1] ?? null) : (elements[0] ?? null);
}
