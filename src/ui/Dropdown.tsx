import {
  type KeyboardEvent,
  type ReactNode,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { classes } from "./Button";
import { CheckIcon, ChevronIcon } from "./icons";
import { dropdownKey, typeAheadIndex } from "./keyboard";

/** One entry of a dropdown's menu. */
export interface DropdownOption {
  /** Stable and unique within the dropdown. */
  key: string;
  /** The text shown, also what typing searches. */
  label: string;
  /** Options with the same group are listed together under its name. */
  group?: string;
  /** Before the label, in the menu and in the dropdown when picked. */
  icon?: ReactNode;
  /** After the label, in the menu only: tags, badges. Read with the label. */
  extra?: ReactNode;
}

interface DropdownProps {
  /** What is picked, for screen readers (e.g. "Side A"). */
  label: string;
  options: readonly DropdownOption[];
  /** The picked option's key; none: `placeholder` shows. */
  value: string | undefined;
  onChange: (key: string) => void;
  /** Shown when nothing is picked, e.g. "Loading…". */
  placeholder?: string;
  /** Before the value: a side badge. The picked option's icon follows it. */
  leading?: ReactNode;
  disabled?: boolean;
  className?: string;
}

/** How long typed letters add up to one search, as in a native menu. */
const TYPE_AHEAD_MS = 500;

/**
 * A 30 px dropdown with its own menu, so the menu can show icons, tags and
 * groups in the Night Lens look. Built as a WAI-ARIA "select-only combobox":
 * focus stays on the dropdown, the menu is a listbox and the active option is
 * announced through `aria-activedescendant`. Keys: see `dropdownKey`; typing
 * jumps to the option that starts with the letters, open or closed.
 */
export function Dropdown({
  label,
  options,
  value,
  onChange,
  placeholder = "",
  leading,
  disabled = false,
  className,
}: DropdownProps) {
  const id = useId();
  const listId = `${id}-list`;
  const optionId = (index: number) => `${id}-option-${index}`;
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const optionEls = useRef<(HTMLLIElement | null)[]>([]);
  const typed = useRef({ text: "", timer: 0 });

  const picked = options.findIndex((o) => o.key === value);
  const pickedOption = picked === -1 ? undefined : options[picked];
  const shown = open ? Math.min(active, options.length - 1) : -1;

  // A dropdown that becomes disabled or loses its options closes.
  const canOpen = !disabled && options.length > 0;
  useEffect(() => {
    if (!canOpen) setOpen(false);
  }, [canOpen]);

  useEffect(() => () => window.clearTimeout(typed.current.timer), []);

  // Keep the active option in view while the keys move through a long menu.
  useLayoutEffect(() => {
    if (shown >= 0) optionEls.current[shown]?.scrollIntoView?.({ block: "nearest" });
  }, [shown]);

  const openAt = (index: number) => {
    setActive(index);
    setOpen(true);
  };
  const pick = (index: number) => {
    setOpen(false);
    const option = options[index];
    if (option && option.key !== value) onChange(option.key);
  };

  /**
   * Typing a letter: opens the menu on the matching option; no match changes
   * nothing. A space counts only within a search ("main · app").
   */
  const typeAhead = (char: string): boolean => {
    const state = typed.current;
    if (char === " " && state.text === "") return false;
    window.clearTimeout(state.timer);
    state.text += char;
    state.timer = window.setTimeout(() => {
      state.text = "";
    }, TYPE_AHEAD_MS);
    const from = open ? shown : picked;
    const match = typeAheadIndex(
      options.map((o) => o.label),
      state.text,
      from,
    );
    if (match !== -1) openAt(match);
    return true;
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (!canOpen) return;
    const printable =
      event.key.length === 1 && !event.ctrlKey && !event.metaKey && !event.altKey;
    if (printable && typeAhead(event.key)) {
      event.preventDefault();
      return;
    }
    const action = dropdownKey(event, open, open ? shown : picked, options.length);
    if (!action) return;
    if (!(action.type === "pick" && action.keepDefault)) event.preventDefault();
    switch (action.type) {
      case "open":
        openAt(action.active);
        break;
      case "move":
        setActive(action.active);
        break;
      case "pick":
        pick(action.index);
        break;
      case "close":
        setOpen(false);
        break;
    }
  };

  // Groups in the order their first option comes; options keep their index.
  const groups: { name: string | undefined; items: { option: DropdownOption; index: number }[] }[] =
    [];
  options.forEach((option, index) => {
    let group = groups.find((g) => g.name === option.group);
    if (!group) {
      group = { name: option.group, items: [] };
      groups.push(group);
    }
    group.items.push({ option, index });
  });

  const renderOption = ({ option, index }: { option: DropdownOption; index: number }) => (
    <li
      key={option.key}
      ref={(el) => {
        optionEls.current[index] = el;
      }}
      id={optionId(index)}
      role="option"
      aria-selected={index === shown}
      // The whole label when the menu cuts a long one.
      title={option.label}
      className={classes(
        "dropdown-option",
        index === shown && "active",
        index === picked && "picked",
      )}
      onMouseMove={() => {
        if (index !== shown) setActive(index);
      }}
      onClick={() => pick(index)}
    >
      <span className="dropdown-check">{index === picked && <CheckIcon size={14} />}</span>
      {option.icon}
      <span className="dropdown-option-label">{option.label}</span>
      {option.extra && <span className="dropdown-option-extra">{option.extra}</span>}
    </li>
  );

  return (
    <div className={classes("dropdown", disabled && "dropdown-disabled", className)}>
      <div
        className="dropdown-button"
        role="combobox"
        tabIndex={disabled ? -1 : 0}
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={listId}
        aria-activedescendant={shown >= 0 ? optionId(shown) : undefined}
        aria-disabled={disabled || undefined}
        onKeyDown={onKeyDown}
        onClick={() => {
          if (!canOpen) return;
          if (open) setOpen(false);
          else openAt(Math.max(picked, 0));
        }}
        onBlur={() => setOpen(false)}
      >
        {/* The label already names it ("Side A"): the badge isn't read as part of the value. */}
        {leading && <span className="dropdown-leading" aria-hidden="true">{leading}</span>}
        {pickedOption?.icon}
        <span className={classes("dropdown-value", !pickedOption && "placeholder")}>
          {pickedOption?.label ?? placeholder}
        </span>
        <span className="dropdown-chevron">
          <ChevronIcon size={14} />
        </span>
      </div>
      <ul
        id={listId}
        className="dropdown-menu"
        role="listbox"
        aria-label={label}
        hidden={!open}
        // Clicks in the menu must not take the focus from the dropdown.
        onMouseDown={(event) => event.preventDefault()}
      >
        {groups.map((group, g) =>
          group.name === undefined ? (
            group.items.map(renderOption)
          ) : (
            <li key={group.name} role="presentation">
              <ul role="group" aria-labelledby={`${id}-group-${g}`} className="dropdown-group">
                <li role="presentation" id={`${id}-group-${g}`} className="dropdown-group-name">
                  {group.name}
                </li>
                {group.items.map(renderOption)}
              </ul>
            </li>
          ),
        )}
      </ul>
    </div>
  );
}
