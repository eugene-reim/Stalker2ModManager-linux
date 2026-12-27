import { useRef, useState } from "react";
import { Check, ChevronDown } from "lucide-react";
import { Menu, type MenuItem } from "./Menu";

export interface SelectOption {
  value: string;
  label: string;
  disabled?: boolean;
}

/**
 * Form select with the app's own popup instead of the GTK-styled native
 * control. The trigger sizes itself to the selected label; the popup is at
 * least as wide as the trigger and grows with its options.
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
  className?: string;
}) {
  const trigger = useRef<HTMLButtonElement>(null);
  const [rect, setRect] = useState<DOMRect | null>(null);
  const [open, setOpen] = useState(false);
  const current = options.find((option) => option.value === value);
  const sizes = {
    sm: "h-7 rounded-md pl-2 pr-1.5 text-xs",
    md: "h-9 rounded-md pl-2.5 pr-2 text-sm",
  } as const;

  const toggle = () => {
    if (!trigger.current) return;
    if (open) {
      setOpen(false);
      return;
    }
    setRect(trigger.current.getBoundingClientRect());
    setOpen(true);
  };

  const items: MenuItem[] = options.map((option) => ({
    key: option.value || "__empty__",
    label: option.label,
    disabled: option.disabled,
    checked: option.value === value,
    icon: <span className="flex h-4 w-4 items-center justify-center">{option.value === value && <Check size={13} />}</span>,
    onSelect: () => onChange(option.value),
  }));

  return (
    <>
      <button
        ref={trigger}
        type="button"
        aria-label={ariaLabel}
        title={title}
        aria-haspopup="listbox"
        aria-expanded={open}
        disabled={disabled}
        onClick={toggle}
        className={`inline-flex ${sizes[size]} max-w-full items-center gap-1.5 border border-line-strong bg-bg text-left text-text hover:bg-hover focus:border-accent focus:outline-none disabled:opacity-50 ${className}`}
      >
        <span className={`min-w-0 flex-1 truncate ${current ? "" : "text-dim"}`}>{current?.label ?? placeholder ?? ""}</span>
        <ChevronDown size={14} className="shrink-0 text-dim" />
      </button>
      {open && rect && (
        <Menu
          x={align === "end" ? rect.right : rect.left}
          y={rect.bottom + 4}
          align={align}
          role="listbox"
          size={size}
          minWidth={rect.width}
          items={items}
          ignore={trigger.current}
          returnFocus={trigger.current}
          onClose={() => setOpen(false)}
        />
      )}
    </>
  );
}
