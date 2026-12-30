import { useMemo, useRef } from "react";
import { Check, ChevronDown } from "lucide-react";
import { Dropdown, type DropdownItem } from "./Dropdown";
import { controlBorderClass, useSurfaceOn, type SurfaceOn } from "./ui";

export interface SelectOption {
  value: string;
  label: string;
  disabled?: boolean;
}

/**
 * Form select with the shared dropdown listbox popup instead of the
 * GTK-styled native control. The trigger sizes itself to the selected label;
 * the popup is at least as wide as the trigger and grows with its options.
 */
export function Select({
  value,
  options,
  onChange,
  ariaLabel,
  title,
  placeholder,
  size = "md",
  align = "start",
  disabled,
  on,
  className = "",
}: {
  value: string;
  options: SelectOption[];
  onChange: (value: string) => void;
  ariaLabel: string;
  title?: string;
  placeholder?: string;
  size?: "sm" | "md";
  align?: "start" | "end";
  disabled?: boolean;
  on?: SurfaceOn;
  className?: string;
}) {
  const surfaceOn = useSurfaceOn(on);
  const current = options.find((option) => option.value === value);
  const sizes = {
    sm: "h-[var(--height-control-sm)] pl-2 pr-1.5 type-ui-control-sm",
    md: "h-[var(--height-control-md)] pl-2.5 pr-2 type-ui-control-md",
  } as const;
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;
  const items: DropdownItem[] = useMemo(
    () =>
      options.map((option) => ({
        key: option.value || "__empty__",
        label: option.label,
        disabled: option.disabled,
        checked: option.value === value,
        icon: (
          <span className="flex h-4 w-4 items-center justify-center">{option.value === value && <Check size={13} />}</span>
        ),
        onSelect: () => onChangeRef.current(option.value),
      })),
    [options, value],
  );

  return (
    <Dropdown
      items={items}
      role="listbox"
      size={size}
      align={align}
      disabled={disabled}
      label={ariaLabel}
      trigger={(triggerProps) => {
        const open = triggerProps["aria-expanded"];
        return (
          <button
            {...triggerProps}
            type="button"
            aria-label={ariaLabel}
            title={title}
            disabled={disabled}
            className={`dropdown-trigger inline-flex ${sizes[size]} max-w-full items-center gap-1.5 rounded-md border bg-control text-left text-text-primary transition-colors disabled:text-text-disabled disabled:opacity-50 ${
              open
                ? "border-border-accent shadow-[inset_0_0_0_var(--border-width)_var(--color-border-accent)]"
                : `${controlBorderClass(surfaceOn)} enabled:hover:border-border-control enabled:hover:bg-elevated`
            } ${className}`}
          >
            <span className={`min-w-0 flex-1 truncate ${current ? "" : "text-text-tertiary"}`}>
              {current?.label ?? placeholder ?? ""}
            </span>
            <ChevronDown
              size={14}
              className={`shrink-0 text-text-secondary transition-transform ${open ? "rotate-180" : ""}`}
            />
          </button>
        );
      }}
    />
  );
}
