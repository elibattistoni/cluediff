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
import {
  CLOSED,
  type DropdownInput,
  dropdownStep,
  groupOptions,
  menuPlacement,
  revealScrollTop,
} from "./dropdownState";
import { CheckIcon, ChevronIcon } from "./icons";

/** One entry of a dropdown's menu. */
export interface DropdownOption {
  /** Stable and unique within the dropdown. */
  key: string;
  /** The text shown, also what typing searches. */
  label: string;
  /** The same text as `label`, drawn with emphasis (e.g. a muted part). */
  rich?: ReactNode;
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
  /** Optional tooltip on the closed control, e.g. a long comparison label. */
  title?: string;
  /**
   * Before the value: a side badge. Decoration only: drawn over the
   * dropdown, outside it, so it is never read as part of the value.
   */
  leading?: ReactNode;
  disabled?: boolean;
  className?: string;
}

/**
 * A 30 px dropdown with its own menu, so the menu can show icons, tags and
 * groups in the Night Lens look. Built as a WAI-ARIA "select-only combobox":
 * focus stays on the dropdown, the menu is a listbox and the active option is
 * announced through `aria-activedescendant`. What keys, clicks and blur do is
 * `dropdownStep` (dropdownState.ts). Without options it is disabled: no Tab
 * stop, no menu.
 */
export function Dropdown({
  label,
  options,
  value,
  onChange,
  placeholder = "",
  title,
  leading,
  disabled = false,
  className,
}: DropdownProps) {
  const id = useId();
  const listId = `${id}-list`;
  const [state, setState] = useState(CLOSED);
  const button = useRef<HTMLDivElement>(null);
  const menu = useRef<HTMLUListElement>(null);
  const optionEls = useRef(new Map<string, HTMLLIElement>());

  const enabled = !disabled && options.length > 0;
  // Keys and clicks follow the order the menu shows, groups together.
  const groups = groupOptions(options);
  const ordered = groups.flatMap((g) => g.items);
  // Each option's place in that order, found once per render.
  const indexOf = new Map(ordered.map((o, i) => [o.key, i] as const));
  const open = state.open && enabled;
  const active =
    open && state.activeKey !== null ? (indexOf.get(state.activeKey) ?? -1) : -1;
  const pickedOption = ordered.find((o) => o.key === value);
  const optionId = (index: number) => `${id}-option-${index}`;
  // Changes when an option is added, removed, moved or renamed.
  const layoutKey = ordered.map((o) => `${o.key}\t${o.label}`).join("\n");

  // A dropdown that becomes disabled or loses its options closes.
  useEffect(() => {
    if (!enabled) setState(CLOSED);
  }, [enabled]);

  const send = (input: DropdownInput) => {
    const step = dropdownStep(state, input, ordered, value, enabled);
    setState(step.state);
    if (step.commit !== undefined) onChange(step.commit);
    return step.handled;
  };

  // Below the dropdown, inside the window, as tall as the room down to the
  // window's bottom.
  const place = () => {
    const list = menu.current;
    const trigger = button.current;
    if (!list || !trigger) return;
    list.style.left = "0px";
    const { left, maxHeight } = menuPlacement(trigger.getBoundingClientRect(), list.offsetWidth, {
      width: window.innerWidth,
      height: window.innerHeight,
    });
    list.style.left = `${left}px`;
    list.style.maxHeight = `${maxHeight}px`;
  };

  // The active option in view, with its group's name if it is the group's
  // first. Scrolls the menu only: `scrollIntoView` would also scroll every
  // container around it, the window included.
  const reveal = () => {
    const list = menu.current;
    const el = active >= 0 ? optionEls.current.get(ordered[active].key) : undefined;
    if (!list || !el) return;
    const name = el.previousElementSibling;
    const top = name?.classList.contains("dropdown-group-name")
      ? (name as HTMLElement).offsetTop
      : el.offsetTop;
    // The menu's 4 px padding, so the row doesn't touch its edge.
    const pad = 4;
    list.scrollTop = revealScrollTop(
      list.scrollTop,
      list.clientHeight,
      Math.max(top - pad, 0),
      el.offsetTop + el.offsetHeight + pad,
    );
  };

  // The latest of both, for the resize listener.
  const latest = useRef({ place, reveal });
  useLayoutEffect(() => {
    latest.current = { place, reveal };
  });

  // On open: from the top of the menu. While open, a window resize places it
  // again and brings the active option back into view.
  useLayoutEffect(() => {
    if (!open) return;
    if (menu.current) menu.current.scrollTop = 0;
    const onResize = () => {
      latest.current.place();
      latest.current.reveal();
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, [open]);

  // Placed on open, and again when the options change (their width may).
  useLayoutEffect(() => {
    if (open) place();
  }, [open, layoutKey]);

  // Revealed when the active option changes or moves; a wheel or scrollbar
  // scroll stays.
  useLayoutEffect(() => {
    if (open) reveal();
  }, [open, state.activeKey, active, layoutKey]);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const handled = send({
      type: "key",
      key: event.key,
      altKey: event.altKey,
      ctrlKey: event.ctrlKey,
      metaKey: event.metaKey,
      now: event.timeStamp,
    });
    if (handled) event.preventDefault();
  };

  const renderOption = (option: DropdownOption) => {
    const index = indexOf.get(option.key) ?? -1;
    return (
      <li
        key={option.key}
        ref={(el) => {
          if (el) optionEls.current.set(option.key, el);
          else optionEls.current.delete(option.key);
        }}
        id={optionId(index)}
        role="option"
        aria-selected={index === active}
        // The whole label when the menu cuts a long one.
        title={option.label}
        className={classes(
          "dropdown-option",
          index === active && "active",
          option === pickedOption && "picked",
        )}
        onMouseMove={() => {
          if (index !== active) send({ type: "hover", key: option.key });
        }}
        onClick={() => send({ type: "choose", key: option.key })}
      >
        <span className="dropdown-check">{option === pickedOption && <CheckIcon size={14} />}</span>
        {option.icon}
        <span className="dropdown-option-label">{option.rich ?? option.label}</span>
        {option.extra && <span className="dropdown-option-extra">{option.extra}</span>}
      </li>
    );
  };

  return (
    <div
      className={classes(
        "dropdown",
        !enabled && "dropdown-disabled",
        leading !== undefined && "dropdown-with-leading",
        className,
      )}
    >
      <div
        ref={button}
        className="dropdown-button"
        role="combobox"
        title={title}
        tabIndex={enabled ? 0 : -1}
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={listId}
        aria-activedescendant={active >= 0 ? optionId(active) : undefined}
        aria-disabled={!enabled || undefined}
        onKeyDown={onKeyDown}
        onClick={() => send({ type: "click" })}
        onBlur={() => send({ type: "blur" })}
      >
        {pickedOption?.icon}
        <span className={classes("dropdown-value", !pickedOption && "placeholder")}>
          {pickedOption?.rich ?? pickedOption?.label ?? placeholder}
        </span>
        <span className="dropdown-chevron">
          <ChevronIcon size={14} />
        </span>
      </div>
      {/* After the button in the page, drawn over its left padding (ui.css). */}
      {leading !== undefined && (
        <span className="dropdown-leading" aria-hidden="true">
          {leading}
        </span>
      )}
      <ul
        ref={menu}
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
