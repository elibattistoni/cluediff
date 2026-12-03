import type { ButtonHTMLAttributes, ReactNode } from "react";

type NativeButton = Omit<ButtonHTMLAttributes<HTMLButtonElement>, "type" | "aria-pressed">;

interface ButtonProps extends NativeButton {
  /** An icon before the label. */
  icon?: ReactNode;
  /** `primary`: the accent colour, for the one main action of a screen. */
  variant?: "default" | "primary";
  /** Makes it a toggle (e.g. "Wrap lines"): on or off, said to screen readers too. */
  pressed?: boolean;
  /** Submits a form; otherwise a plain button. */
  submit?: boolean;
}

/** A 30 px button with an optional icon. */
export function Button({
  icon,
  variant = "default",
  pressed,
  submit,
  className,
  children,
  ...rest
}: ButtonProps) {
  return (
    <button
      {...rest}
      type={submit ? "submit" : "button"}
      aria-pressed={pressed}
      className={classes("button", variant === "primary" && "button-primary", className)}
    >
      {icon}
      {children}
    </button>
  );
}

interface IconButtonProps extends Omit<ButtonProps, "children" | "icon" | "aria-label"> {
  icon: ReactNode;
  /** The button's name for screen readers and its tooltip: required, the icon has no text. */
  label: string;
}

/** A 30 × 30 px button that shows only an icon. */
export function IconButton({ icon, label, className, title, ...rest }: IconButtonProps) {
  return (
    <Button
      {...rest}
      icon={icon}
      aria-label={label}
      title={title ?? label}
      className={classes("icon-button", className)}
    />
  );
}

/** Joins the class names that are set. */
export function classes(...names: (string | false | null | undefined)[]): string {
  return names.filter(Boolean).join(" ");
}
