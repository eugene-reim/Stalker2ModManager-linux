import {
  Fragment,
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
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import { ChevronRight } from "lucide-react";
import {
  clampDropdownMinWidth,
  computeDropdownPosition,
  computeSubmenuPosition,
  edgeActiveIndex,
  initialActiveIndex,
  nextActiveIndex,
  nextTypeaheadQuery,
  shouldResetTypeahead,
  shouldRestoreFocus,
  typeaheadIndex,
  type DropdownAnchor,
  type DropdownDismissReason,
  type DropdownPosition,
  type DropdownSubmenuPosition,
} from "./dropdown-logic.mjs";

export type DropdownRole = "menu" | "listbox";
export type DropdownSize = "sm" | "md";
export type DropdownAlign = "start" | "end";
export type DropdownCloseReason = DropdownDismissReason;

export interface DropdownItemBase {
  /** Stable id used for sanitized row DOM ids and preserving the active row when items change. */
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
  onSelect?: () => void | Promise<void>;
}

/** Submenu entries are single-level leaves and cannot declare another submenu. */
export type DropdownSubmenuItem = DropdownItemBase;

export interface DropdownItem extends DropdownItemBase {
  /**
   * Nested action submenu for `role="menu"` surfaces. Action menus use the
   * ARIA active-descendant pattern: rows stay non-focusable, the menu surface
   * owns focus, and the active row shows the inset focus ring. The submenu
   * trigger opens on hover or when the keyboard-active item receives
   * ArrowRight/Enter/Space (the active-descendant equivalent of focus), and
   * closes on ArrowLeft/Escape/outside click/selection with focus returning to
   * the parent menu or trigger.
   */
  submenu?: DropdownSubmenuItem[];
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

interface SubmenuState {
  index: number;
  key: string;
  anchor: DropdownAnchor;
  focus: boolean;
}

/** Last usable non-menu focus target, so replacing an open menu still restores it. */
let rememberedReturnFocus: HTMLElement | null = null;

// Memory is scoped to one pointer gesture replacing an open menu. Clear any
// stale target before the new gesture closes its menu or opens a replacement.
if (typeof window !== "undefined") {
  window.addEventListener(
    "pointerdown",
    () => {
      rememberedReturnFocus = null;
    },
    true,
  );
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
      if (reason === "outside") {
        rememberReturnFocus(usableReturnFocus(state.returnFocus ?? state.trigger));
      } else {
        rememberedReturnFocus = null;
      }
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
      rememberedReturnFocus = null;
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
      const current = openStateRef.current;
      const preserved = usableReturnFocus(current?.returnFocus ?? current?.trigger ?? null);
      const explicit = usableReturnFocus(opts.returnFocus ?? null);
      const activeElement = document.activeElement;
      const active =
        activeElement instanceof HTMLElement && opts.trigger?.contains(activeElement)
          ? null
          : usableReturnFocus(activeElement);
      const remembered = usableReturnFocus(rememberedReturnFocus);
      rememberedReturnFocus = null;
      const returnFocus = explicit ?? preserved ?? active ?? remembered;
      openWith({
        anchor: { left: x, top: y, right: x, bottom: y, width: 0, height: 0, pointer: true },
        trigger: opts.trigger ?? null,
        contextTrigger: opts.contextTrigger ?? null,
        returnFocus,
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

function dropdownItemClassName({
  item,
  isActive,
  selected,
  keyboard,
  rowSize,
}: {
  item: DropdownItem;
  isActive: boolean;
  selected: boolean;
  keyboard: boolean;
  rowSize: string;
}) {
  return [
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
      ? "shadow-[inset_0_0_0_var(--focus-ring-width)_var(--color-focus-ring)]"
      : "",
  ]
    .filter(Boolean)
    .join(" ");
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
  const [submenuState, setSubmenuState] = useState<SubmenuState | null>(null);
  const submenuRef = useRef<HTMLDivElement>(null);
  const submenuStateRef = useRef<SubmenuState | null>(null);
  submenuStateRef.current = submenuState;
  const typeaheadRef = useRef<{ query: string; timer: number | null }>({ query: "", timer: null });
  const previousItemsRef = useRef(items);
  const clampedMinWidth = minWidth === undefined ? undefined : clampDropdownMinWidth(minWidth, window.innerWidth);
  const activeItem = active !== null ? items[active] : undefined;
  const activeId = activeItem ? itemDomId(menuId, activeItem.key) : undefined;

  const openSubmenuFor = (index: number, focus: boolean) => {
    if (role !== "menu") return;
    const item = items[index];
    if (!item || item.disabled || !item.submenu?.length) return;
    const current = submenuStateRef.current;
    const activeNode = document.activeElement;
    const focusWasInSubmenu =
      activeNode instanceof Node && !!submenuRef.current?.contains(activeNode);
    if (current && current.index === index && current.key === item.key) {
      if (focus) {
        setSubmenuState((previous) => (previous ? { ...previous, focus: true } : previous));
        submenuRef.current?.focus({ preventScroll: true });
      } else {
        if (current.focus) setSubmenuState((previous) => (previous ? { ...previous, focus: false } : previous));
        if (focusWasInSubmenu) menuRef.current?.focus({ preventScroll: true });
      }
      return;
    }
    const node = document.getElementById(itemDomId(menuId, item.key));
    if (!node) return;
    const rect = node.getBoundingClientRect();
    setSubmenuState({
      index,
      key: item.key,
      focus,
      anchor: {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
        width: rect.width,
        height: rect.height,
      },
    });
    if (focusWasInSubmenu && !focus) {
      menuRef.current?.focus({ preventScroll: true });
    }
  };

  const closeSubmenu = (focusParent: boolean) => {
    const current = submenuStateRef.current;
    if (!current) return;
    const activeNode = document.activeElement;
    // `focus` records keyboard ownership even if the submenu unmounted with
    // the items change that triggered closeSubmenu, before this effect ran.
    const focusWasInSubmenu =
      current.focus || (activeNode instanceof Node && !!submenuRef.current?.contains(activeNode));
    setSubmenuState(null);
    if (focusParent) {
      setActive(current.index);
      menuRef.current?.focus({ preventScroll: true });
    } else if (focusWasInSubmenu) {
      menuRef.current?.focus({ preventScroll: true });
    }
  };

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
    const previousItems = previousItemsRef.current;
    previousItemsRef.current = items;
    if (previousItems === items) return;
    setActive((current) => {
      if (current === null) return initialActiveIndex(items);
      const previousKey = previousItems[current]?.key;
      if (previousKey !== undefined) {
        const nextIndex = items.findIndex((item) => item.key === previousKey);
        if (nextIndex !== -1 && !items[nextIndex].disabled) return nextIndex;
      }
      if (current < items.length && !items[current].disabled) return current;
      return initialActiveIndex(items);
    });
  }, [items]);

  useLayoutEffect(() => {
    if (!activeId) return;
    const node = document.getElementById(activeId);
    node?.scrollIntoView({ block: "nearest" });
  }, [activeId, menuId]);

  useEffect(() => {
    if (!submenuState) return;
    const item = items[submenuState.index];
    if (!item || item.key !== submenuState.key || !item.submenu?.length) {
      closeSubmenu(false);
    }
  }, [items, submenuState]);

  useEffect(() => {
    if (!position) return;
    const menuEl = menuRef.current;
    if (!menuEl) return;
    if (document.activeElement === menuEl || menuEl.contains(document.activeElement)) return;
    if (submenuRef.current?.contains(document.activeElement)) return;
    menuEl.focus({ preventScroll: true });
  }, [position]);

  useEffect(() => {
    const menuEl = menuRef.current;
    const submenuEl = submenuRef.current;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target;
      if (!(target instanceof Node)) return;
      if (menuEl?.contains(target)) return;
      if (submenuEl?.contains(target)) return;
      if (trigger?.contains(target) && (!contextMenu || event.button === 2)) return;
      if (contextTrigger?.contains(target) && event.button === 2) return;
      onClose("outside");
    };
    const onScroll = (event: Event) => {
      const target = event.target;
      if (target instanceof Node && menuEl?.contains(target)) {
        if (submenuStateRef.current) closeSubmenu(false);
        return;
      }
      if (target instanceof Node && submenuEl?.contains(target)) return;
      if (target === window || target instanceof Document) {
        onClose("scroll");
        return;
      }
      if (target instanceof Node && trigger && (trigger.contains(target) || target.contains(trigger))) {
        onClose("scroll");
      }
    };
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      event.preventDefault();
      if (submenuState) {
        closeSubmenu(true);
        return;
      }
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
  }, [contextMenu, contextTrigger, onClose, trigger, submenuState]);

  useEffect(
    () => () => {
      if (typeaheadRef.current.timer !== null) window.clearTimeout(typeaheadRef.current.timer);
    },
    [],
  );

  const selectIndex = (index: number) => {
    const item = items[index];
    if (!item || item.disabled) return;
    if (item.submenu?.length) {
      setActive(index);
      openSubmenuFor(index, true);
      return;
    }
    onClose("select");
    void item.onSelect?.();
  };

  const resetTypeahead = () => {
    if (typeaheadRef.current.timer !== null) window.clearTimeout(typeaheadRef.current.timer);
    typeaheadRef.current.query = "";
    typeaheadRef.current.timer = null;
  };

  const leaveByTab = (backward: boolean) => {
    const menuEl = menuRef.current;
    const reference = resolveTabReference(trigger, returnFocus, menuEl);
    const target = findAdjacentFocusable(reference, backward, menuEl);
    onClose("tab");
    const fallback =
      reference && canFocusElement(reference)
        ? reference
        : returnFocus && canFocusElement(returnFocus)
          ? returnFocus
          : trigger && canFocusElement(trigger)
            ? trigger
            : null;
    const finalTarget = target ?? fallback;
    if (finalTarget?.isConnected) finalTarget.focus({ preventScroll: true });
    else if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
  };

  const handleKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (shouldResetTypeahead(event.key)) resetTypeahead();
    switch (event.key) {
      case "ArrowRight": {
        if (active === null) return;
        const item = items[active];
        if (!item?.submenu?.length || item.disabled) {
          if (submenuStateRef.current) closeSubmenu(false);
          return;
        }
        event.preventDefault();
        event.stopPropagation();
        setKeyboard(true);
        openSubmenuFor(active, true);
        return;
      }
      case "ArrowLeft": {
        if (!submenuState) return;
        event.preventDefault();
        event.stopPropagation();
        closeSubmenu(true);
        return;
      }
      case "ArrowDown":
        event.preventDefault();
        event.stopPropagation();
        if (submenuStateRef.current) closeSubmenu(false);
        setActive((current) => nextActiveIndex(items, current, 1));
        setKeyboard(true);
        return;
      case "ArrowUp":
        event.preventDefault();
        event.stopPropagation();
        if (submenuStateRef.current) closeSubmenu(false);
        setActive((current) => nextActiveIndex(items, current, -1));
        setKeyboard(true);
        return;
      case "Home":
        event.preventDefault();
        event.stopPropagation();
        if (submenuStateRef.current) closeSubmenu(false);
        setActive(edgeActiveIndex(items, false));
        setKeyboard(true);
        return;
      case "End":
        event.preventDefault();
        event.stopPropagation();
        if (submenuStateRef.current) closeSubmenu(false);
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
        leaveByTab(event.shiftKey);
        return;
      }
      default:
        break;
    }
    if (event.key.length === 1 && !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault();
      event.stopPropagation();
      const step = nextTypeaheadQuery(typeaheadRef.current.query, event.key);
      if (typeaheadRef.current.timer !== null) window.clearTimeout(typeaheadRef.current.timer);
      typeaheadRef.current.query = step.query;
      typeaheadRef.current.timer = window.setTimeout(() => {
        typeaheadRef.current.query = "";
        typeaheadRef.current.timer = null;
      }, TYPEAHEAD_RESET_MS);
      const next = typeaheadIndex(items, step.query, active, step.extend);
      if (next !== null) {
        if (submenuStateRef.current) closeSubmenu(false);
        setActive(next);
        setKeyboard(true);
      }
    }
  };

  const rowSize =
    size === "sm"
      ? "h-[var(--height-control-sm)] px-2 type-ui-control-sm"
      : "h-[var(--height-control-md)] px-2.5 type-ui-control-md";
  const headingClass =
    size === "sm"
      ? "truncate px-2 pb-1 pt-0.5 type-ui-caption text-text-secondary"
      : "truncate px-2.5 pb-1 pt-1 type-ui-caption text-text-secondary";

  return createPortal(
    <div
      ref={menuRef}
      id={menuId}
      role={role}
      aria-label={label ?? heading}
      aria-activedescendant={activeId}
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
      className="dropdown-menu fixed z-50 max-h-[calc(100vh_-_var(--space-16))] w-max max-w-[min(calc(var(--space-48)_*_7_+_var(--space-16)),calc(100vw_-_var(--space-16)))] overflow-y-auto rounded-lg border border-border-overlay bg-overlay p-1 text-text-primary shadow-[0_var(--space-8)_var(--space-24)_var(--color-shadow),0_var(--space-2)_var(--space-4)_var(--color-shadow-soft)]"
    >
      {heading && (
        <div role="presentation" className={headingClass} title={heading}>
          {heading}
        </div>
      )}
      {items.map((item, index) => {
        const isActive = active === index;
        const selected = !!item.checked;
        const submenuOpen = submenuState?.index === index && submenuState.key === item.key;
        const rowClass = dropdownItemClassName({ item, isActive, selected, keyboard, rowSize });
        const submenuMenuId = `${menuId}-submenu-${sanitizeItemKey(item.key)}`;
        return (
          <Fragment key={item.key}>
            {item.separated && (
              <div
                role={role === "menu" ? "separator" : "presentation"}
                aria-hidden={role === "listbox" ? true : undefined}
                className="my-0.5 border-t border-border-subtle"
              />
            )}
            <div
              id={itemDomId(menuId, item.key)}
              role={itemRole(role, item)}
              aria-selected={role === "listbox" ? selected : undefined}
              aria-checked={role === "menu" && item.checked !== undefined ? item.checked : undefined}
              aria-haspopup={item.submenu ? "menu" : undefined}
              aria-expanded={item.submenu ? submenuOpen : undefined}
              aria-controls={item.submenu && submenuOpen ? submenuMenuId : undefined}
              aria-disabled={item.disabled || undefined}
              title={item.disabled ? item.hint : undefined}
              onMouseDown={(event) => event.preventDefault()}
              onMouseEnter={() => {
                if (item.disabled) return;
                setActive(index);
                setKeyboard(false);
                if (item.submenu?.length) openSubmenuFor(index, false);
              }}
              onMouseMove={() => {
                if (!item.submenu?.length && submenuStateRef.current) closeSubmenu(false);
              }}
              onClick={() => selectIndex(index)}
              className={rowClass}
            >
              {item.icon !== undefined && (
                <span className="flex h-4 w-4 shrink-0 items-center justify-center opacity-80">{item.icon}</span>
              )}
              <span className="min-w-0 flex-1 truncate">{item.label}</span>
              {item.trailing && <span className="shrink-0 text-text-secondary">{item.trailing}</span>}
              {item.submenu?.length ? (
                <span className="shrink-0 text-text-secondary">
                  <ChevronRight size={14} />
                </span>
              ) : null}
            </div>
          </Fragment>
        );
      })}
      {submenuState && role === "menu" && items[submenuState.index]?.key === submenuState.key ? (
        <DropdownSubmenu
          key={`${submenuState.key}:${submenuState.anchor.left}:${submenuState.anchor.top}`}
          menuId={`${menuId}-submenu-${sanitizeItemKey(submenuState.key)}`}
          parentItemId={itemDomId(menuId, submenuState.key)}
          label={items[submenuState.index].label}
          items={items[submenuState.index].submenu ?? []}
          size={size}
          anchor={submenuState.anchor}
          requestFocus={submenuState.focus}
          surfaceRef={submenuRef}
          onCloseSubmenu={(focusParent) => closeSubmenu(focusParent)}
          onSelectItem={(item) => {
            onClose("select");
            void item.onSelect?.();
          }}
          onTab={leaveByTab}
        />
      ) : null}
    </div>,
    document.body,
  );
}

interface DropdownSubmenuProps {
  menuId: string;
  parentItemId: string;
  label: string;
  items: DropdownSubmenuItem[];
  size: DropdownSize;
  anchor: DropdownAnchor;
  requestFocus: boolean;
  surfaceRef: RefObject<HTMLDivElement>;
  onCloseSubmenu: (focusParent: boolean) => void;
  onSelectItem: (item: DropdownSubmenuItem) => void;
  onTab: (backward: boolean) => void;
}

function DropdownSubmenu({
  menuId,
  parentItemId,
  label,
  items,
  size,
  anchor,
  requestFocus,
  surfaceRef,
  onCloseSubmenu,
  onSelectItem,
  onTab,
}: DropdownSubmenuProps) {
  const [position, setPosition] = useState<DropdownSubmenuPosition | null>(null);
  const [active, setActive] = useState<number | null>(() => initialActiveIndex(items));
  const [keyboard, setKeyboard] = useState(requestFocus);
  const typeaheadRef = useRef<{ query: string; timer: number | null }>({ query: "", timer: null });
  const activeItem = active !== null ? items[active] : undefined;
  const activeId = activeItem ? itemDomId(menuId, activeItem.key) : undefined;

  useLayoutEffect(() => {
    const el = surfaceRef.current;
    if (!el) return;
    const box = el.getBoundingClientRect();
    const contentHeight = el.scrollHeight + (el.offsetHeight - el.clientHeight);
    const next = computeSubmenuPosition({
      anchor,
      menuHeight: contentHeight,
      menuWidth: box.width,
      viewport: { width: window.innerWidth, height: window.innerHeight },
      margin: 8,
      offset: 4,
    });
    setPosition((prev) =>
      prev &&
      prev.left === next.left &&
      prev.top === next.top &&
      prev.maxHeight === next.maxHeight &&
      prev.side === next.side
        ? prev
        : next,
    );
  }, [anchor, items, size, surfaceRef]);

  useEffect(() => {
    if (!requestFocus) return;
    setKeyboard(true);
    if (!position) return;
    const el = surfaceRef.current;
    if (!el) return;
    if (document.activeElement === el || el.contains(document.activeElement)) return;
    el.focus({ preventScroll: true });
  }, [position, requestFocus, surfaceRef]);

  useEffect(() => {
    if (!activeId) return;
    document.getElementById(activeId)?.scrollIntoView({ block: "nearest" });
  }, [activeId, menuId]);

  useEffect(
    () => () => {
      if (typeaheadRef.current.timer !== null) window.clearTimeout(typeaheadRef.current.timer);
    },
    [],
  );

  const selectSubmenuIndex = (index: number) => {
    const item = items[index];
    if (!item || item.disabled) return;
    onSelectItem(item);
  };

  const handleKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (shouldResetTypeahead(event.key)) {
      if (typeaheadRef.current.timer !== null) window.clearTimeout(typeaheadRef.current.timer);
      typeaheadRef.current.query = "";
      typeaheadRef.current.timer = null;
    }
    switch (event.key) {
      case "ArrowLeft":
        event.preventDefault();
        event.stopPropagation();
        onCloseSubmenu(true);
        return;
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
        if (active !== null) selectSubmenuIndex(active);
        return;
      }
      case "Tab": {
        event.preventDefault();
        event.stopPropagation();
        onTab(event.shiftKey);
        return;
      }
      default:
        break;
    }
    if (event.key.length === 1 && !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault();
      event.stopPropagation();
      const step = nextTypeaheadQuery(typeaheadRef.current.query, event.key);
      if (typeaheadRef.current.timer !== null) window.clearTimeout(typeaheadRef.current.timer);
      typeaheadRef.current.query = step.query;
      typeaheadRef.current.timer = window.setTimeout(() => {
        typeaheadRef.current.query = "";
        typeaheadRef.current.timer = null;
      }, TYPEAHEAD_RESET_MS);
      const next = typeaheadIndex(items, step.query, active, step.extend);
      if (next !== null) {
        setActive(next);
        setKeyboard(true);
      }
    }
  };

  const rowSize =
    size === "sm"
      ? "h-[var(--height-control-sm)] px-2 type-ui-control-sm"
      : "h-[var(--height-control-md)] px-2.5 type-ui-control-md";

  return createPortal(
    <div
      ref={surfaceRef}
      id={menuId}
      role="menu"
      aria-label={label}
      aria-activedescendant={activeId}
      tabIndex={-1}
      onKeyDown={handleKeyDown}
      data-parent-item={parentItemId}
      style={{
        left: position?.left ?? 0,
        top: position?.top ?? 0,
        maxHeight: position?.maxHeight,
        visibility: position ? "visible" : "hidden",
        outline: "none",
      }}
      className="dropdown-menu fixed z-50 max-h-[calc(100vh_-_var(--space-16))] w-max max-w-[min(calc(var(--space-48)_*_7_+_var(--space-16)),calc(100vw_-_var(--space-16)))] overflow-y-auto rounded-lg border border-border-overlay bg-overlay p-1 text-text-primary shadow-[0_var(--space-8)_var(--space-24)_var(--color-shadow),0_var(--space-2)_var(--space-4)_var(--color-shadow-soft)]"
    >
      {items.map((item, index) => {
        const isActive = active === index;
        const selected = !!item.checked;
        const rowClass = dropdownItemClassName({ item, isActive, selected, keyboard, rowSize });
        return (
          <Fragment key={item.key}>
            {item.separated && (
              <div role="separator" className="my-0.5 border-t border-border-subtle" />
            )}
            <div
              id={itemDomId(menuId, item.key)}
              role={itemRole("menu", item)}
              aria-checked={item.checked !== undefined ? item.checked : undefined}
              aria-disabled={item.disabled || undefined}
              title={item.disabled ? item.hint : undefined}
              onMouseDown={(event) => event.preventDefault()}
              onMouseEnter={() => {
                if (item.disabled) return;
                setActive(index);
                setKeyboard(false);
              }}
              onClick={() => selectSubmenuIndex(index)}
              className={rowClass}
            >
              {item.icon !== undefined && (
                <span className="flex h-4 w-4 shrink-0 items-center justify-center opacity-80">{item.icon}</span>
              )}
              <span className="min-w-0 flex-1 truncate">{item.label}</span>
              {item.trailing && <span className="shrink-0 text-text-secondary">{item.trailing}</span>}
            </div>
          </Fragment>
        );
      })}
    </div>,
    document.body,
  );
}

const FOCUSABLE_SELECTOR = [
  "a[href]:not([tabindex='-1'])",
  "button:not([disabled]):not([tabindex='-1'])",
  "input:not([disabled]):not([type='hidden']):not([tabindex='-1'])",
  "select:not([disabled]):not([tabindex='-1'])",
  "textarea:not([disabled]):not([tabindex='-1'])",
  "[tabindex]:not([tabindex='-1'])",
].join(",");

function sanitizeItemKey(key: string): string {
  const safe = key.replace(/[^a-zA-Z0-9_-]+/g, "-").replace(/^-+|-+$/g, "");
  return safe || "item";
}

function itemDomId(menuId: string, key: string): string {
  return `${menuId}-item-${sanitizeItemKey(key)}`;
}

function isMenuScoped(element: Element): boolean {
  return !!element.closest('[role="menu"], [role="listbox"]');
}

function usableReturnFocus(element: Element | null | undefined): HTMLElement | null {
  if (!(element instanceof HTMLElement)) return null;
  if (element === document.body || element === document.documentElement) return null;
  if (!element.isConnected || isMenuScoped(element)) return null;
  if (!element.matches(FOCUSABLE_SELECTOR) && !element.hasAttribute("tabindex")) return null;
  return element;
}

function rememberReturnFocus(element: HTMLElement | null): void {
  if (element) rememberedReturnFocus = element;
}

function isVisibleElement(element: HTMLElement): boolean {
  if (element.hasAttribute("hidden")) return false;
  const rect = element.getBoundingClientRect();
  if (rect.width === 0 && rect.height === 0) return false;
  const style = window.getComputedStyle(element);
  return style.display !== "none" && style.visibility !== "hidden";
}

function isTabbableElement(element: HTMLElement): boolean {
  if (element.hasAttribute("disabled")) return false;
  if (element.tabIndex < 0) return false;
  return element.matches(FOCUSABLE_SELECTOR) && !element.closest("[inert]") && isVisibleElement(element);
}

function canFocusElement(element: HTMLElement): boolean {
  if (element.hasAttribute("disabled")) return false;
  if (element.closest("[inert]") || !isVisibleElement(element)) return false;
  return isTabbableElement(element) || (element.hasAttribute("tabindex") && element.tabIndex >= -1);
}

function resolveTabReference(
  trigger: HTMLElement | null,
  returnFocus: HTMLElement | null,
  menu: HTMLElement | null,
): HTMLElement | null {
  const candidates = [trigger, returnFocus].filter(
    (candidate): candidate is HTMLElement => !!candidate && candidate.isConnected && !menu?.contains(candidate),
  );
  return (
    candidates.find((candidate) => isTabbableElement(candidate)) ??
    candidates.find((candidate) => canFocusElement(candidate)) ??
    candidates[0] ??
    null
  );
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
      el.tabIndex >= 0 &&
      isVisibleElement(el),
  );
  if (!reference || !reference.isConnected) return null;
  const index = elements.indexOf(reference);
  if (index !== -1) return backward ? (elements[index - 1] ?? null) : (elements[index + 1] ?? null);
  if (backward) {
    for (let index = elements.length - 1; index >= 0; index -= 1) {
      const el = elements[index];
      if (reference.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_PRECEDING) return el;
    }
    return null;
  }
  for (const el of elements) {
    if (reference.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING) return el;
  }
  return null;
}
