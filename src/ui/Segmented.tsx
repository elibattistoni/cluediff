import { type KeyboardEvent, type ReactNode, useRef } from "react";
import { classes } from "./Button";
import { nextIndex, tabStopIndex } from "./keyboard";

export interface Segment<K extends string> {
  key: K;
  label: ReactNode;
  /** The option's tooltip. */
  title?: string;
}

interface SegmentedProps<K extends string> {
  /** The switch's name for screen readers (e.g. "Files shown"). */
  label: string;
  options: readonly Segment<K>[];
  value: K;
  onChange: (key: K) => void;
}

/**
 * A switch of a few joined options, one of them on (e.g. "Changed | All"):
 * a WAI-ARIA radio group, one Tab stop on the option that is on.
 * Left/Right (wrapping at the ends), Home and End move to another option
 * and turn it on; a click turns one on.
 */
export function Segmented<K extends string>({ label, options, value, onChange }: SegmentedProps<K>) {
  const buttons = useRef<(HTMLButtonElement | null)[]>([]);
  const selected = options.findIndex((option) => option.key === value);
  const tabStop = tabStopIndex(selected, options.length);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const focused = buttons.current.indexOf(event.target as HTMLButtonElement);
    const to = nextIndex(event.key, focused, options.length, "horizontal", true);
    if (to === null) return;
    event.preventDefault();
    onChange(options[to].key);
    buttons.current[to]?.focus();
  };

  return (
    <div className="segmented" role="radiogroup" aria-label={label} onKeyDown={onKeyDown}>
      {options.map((option, index) => (
        <button
          key={option.key}
          ref={(el) => {
            buttons.current[index] = el;
          }}
          type="button"
          role="radio"
          aria-checked={index === selected}
          tabIndex={index === tabStop ? 0 : -1}
          title={option.title}
          className={classes("segmented-option", index === selected && "selected")}
          onClick={() => onChange(option.key)}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}
