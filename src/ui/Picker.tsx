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
 * A 30 px dropdown: the browser's own `<select>`, styled. It keeps the native
 * keyboard handling (arrows, type to search, Enter, Escape) and menu; a custom
 * menu with icons inside it is T140. Wrapped in a `<label>`, so a click on the
 * badge or icon focuses the select too.
 */
export function Picker({ label, leading, onChange, className, children, ...rest }: PickerProps) {
  return (
    <label className={classes("picker", rest.disabled && "picker-disabled", className)}>
      {leading}
      <select {...rest} aria-label={label} onChange={(e) => onChange(e.target.value)}>
        {children}
      </select>
      <span className="picker-chevron">
        <ChevronIcon size={14} />
      </span>
    </label>
  );
}
