import type { ReactNode, SelectHTMLAttributes } from "react";
import { classes } from "./Button";
import { ChevronIcon } from "./icons";

interface PickerProps extends Omit<SelectHTMLAttributes<HTMLSelectElement>, "onChange"> {
  /** What is picked, for screen readers (e.g. "Side A"). */
  label: string;
  /** Shown before the value: a side badge, an icon. */
  leading?: ReactNode;
  onChange: (value: string) => void;
  /** The `<option>` and `<optgroup>` elements. */
  children: ReactNode;
}

/**
 * A 30 px dropdown. The browser's own `<select>`, styled: it keeps the native
 * keyboard handling (arrows, type to search, Enter, Escape) and menu. A custom
 * menu with icons inside it is T140.
 */
export function Picker({ label, leading, onChange, className, children, ...rest }: PickerProps) {
  return (
    <span className={classes("picker", rest.disabled && "picker-disabled", className)}>
      {leading}
      <select {...rest} aria-label={label} onChange={(e) => onChange(e.target.value)}>
        {children}
      </select>
      <span className="picker-chevron">
        <ChevronIcon size={14} />
      </span>
    </span>
  );
}
