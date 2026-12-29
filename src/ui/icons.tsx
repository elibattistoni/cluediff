/*
 * Outline icons: 24 px grid, 2 px stroke, round caps and joins, drawn in
 * `currentColor` (docs/design.md, "Icons"). Shapes copied unchanged from
 * Lucide 1.86.0 (https://lucide.dev): ISC licence, and MIT for the icons
 * Lucide took from Feather (here arrow-right, check, chevron-down, minus,
 * plus and x, as listed in that licence). Full text, which must stay with these
 * icons: icons-LICENSE.txt.
 *
 * To add one: copy the shapes inside <svg> from icons/<name>.svg in the
 * lucide-icons/lucide repository, at a release tag, and check that
 * icons-LICENSE.txt still matches that tag's LICENSE.
 */
import type { ReactNode } from "react";

/** Icons are decoration: the control around them carries the name. */
function Icon({ children, size = 16 }: { children: ReactNode; size?: number }) {
  return (
    <svg
      className="icon"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={2}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      {children}
    </svg>
  );
}

interface IconProps {
  size?: number;
}

/** Repository (Lucide "folder"). */
export const RepoIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" />
  </Icon>
);

/** Branch (Lucide "git-branch"). */
export const BranchIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M15 6a9 9 0 0 0-9 9V3" />
    <circle cx="18" cy="6" r="3" />
    <circle cx="6" cy="18" r="3" />
  </Icon>
);

/** Worktree (Lucide "folder-git-2"). */
export const WorktreeIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M18 19a5 5 0 0 1-5-5v8" />
    <path d="M9 20H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H20a2 2 0 0 1 2 2v5" />
    <circle cx="13" cy="12" r="2" />
    <circle cx="20" cy="19" r="2" />
  </Icon>
);

/** Commit (Lucide "git-commit-horizontal"). */
export const CommitIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <circle cx="12" cy="12" r="3" />
    <line x1="3" x2="9" y1="12" y2="12" />
    <line x1="15" x2="21" y1="12" y2="12" />
  </Icon>
);

/** Refresh (Lucide "refresh-cw"). */
export const RefreshIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8" />
    <path d="M21 3v5h-5" />
    <path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16" />
    <path d="M8 16H3v5" />
  </Icon>
);

/** Wrap lines (Lucide "text-wrap"). */
export const WrapIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="m16 16-3 3 3 3" />
    <path d="M3 12h14.5a1 1 0 0 1 0 7H13" />
    <path d="M3 19h6" />
    <path d="M3 5h18" />
  </Icon>
);

/** "Compare to" (Lucide "arrow-right"). */
export const ArrowIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M5 12h14" />
    <path d="m12 5 7 7-7 7" />
  </Icon>
);

/** Chevron (Lucide "chevron-down"). */
export const ChevronIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="m6 9 6 6 6-6" />
  </Icon>
);

/** The picked option in a menu (Lucide "check"). */
export const CheckIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M20 6 9 17l-5-5" />
  </Icon>
);

/** Collapse (Lucide "chevrons-down-up"). */
export const CollapseIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="m7 20 5-5 5 5" />
    <path d="m7 4 5 5 5-5" />
  </Icon>
);

/*
 * Change kinds in the file list (KindBadge, docs/design.md "Change kinds").
 * The badge draws them at 12 px with a thicker stroke (ui.css).
 */

/** Added (Lucide "plus"). */
export const PlusIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M5 12h14" />
    <path d="M12 5v14" />
  </Icon>
);

/** Deleted (Lucide "minus"). */
export const MinusIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M5 12h14" />
  </Icon>
);

/** Modified: a filled dot (Lucide "circle-small", filled). */
export const DotIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <circle cx="12" cy="12" r="6" fill="currentColor" />
  </Icon>
);

/** Type changed, e.g. a file became a symlink (Lucide "arrow-left-right"). */
export const SwapIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M8 3 4 7l4 4" />
    <path d="M4 7h16" />
    <path d="m16 21 4-4-4-4" />
    <path d="M20 17H4" />
  </Icon>
);

/** Copied (Lucide "copy"). */
export const CopyIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <rect width="14" height="14" x="8" y="8" rx="2" ry="2" />
    <path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" />
  </Icon>
);

/** The "Ignored" toggle of the Files tab (Lucide "eye"). */
export const EyeIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0" />
    <circle cx="12" cy="12" r="3" />
  </Icon>
);

/** An ignored name in the Files tab: not compared (Lucide "circle-dashed"). */
export const DashedCircleIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M10.1 2.182a10 10 0 0 1 3.8 0" />
    <path d="M13.9 21.818a10 10 0 0 1-3.8 0" />
    <path d="M17.609 3.721a10 10 0 0 1 2.69 2.7" />
    <path d="M2.182 13.9a10 10 0 0 1 0-3.8" />
    <path d="M20.279 17.609a10 10 0 0 1-2.7 2.69" />
    <path d="M21.818 10.1a10 10 0 0 1 0 3.8" />
    <path d="M3.721 6.391a10 10 0 0 1 2.7-2.69" />
    <path d="M6.391 20.279a10 10 0 0 1-2.69-2.7" />
  </Icon>
);

/** The Files view of the left panel (Lucide "files"). */
export const FilesIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M15 2h-4a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V8" />
    <path d="M16.706 2.706A2.4 2.4 0 0 0 15 2v5a1 1 0 0 0 1 1h5a2.4 2.4 0 0 0-.706-1.706z" />
    <path d="M5 7a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 1.732-1" />
  </Icon>
);

/**
 * The History view of the left panel (Lucide "rotate-ccw-clock", which
 * Lucide 1.86.0 also names "history", deprecated).
 */
export const HistoryIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" />
    <path d="M3 3v5h5" />
    <path d="M12 7v5l4 2" />
  </Icon>
);

/** The pull requests view of the left panel (Lucide "git-pull-request"). */
export const PullRequestIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <circle cx="18" cy="18" r="3" />
    <circle cx="6" cy="6" r="3" />
    <path d="M13 6h3a2 2 0 0 1 2 2v7" />
    <line x1="6" x2="6" y1="9" y2="21" />
  </Icon>
);

/** Back to the A/B pair a History click replaced (Lucide "undo-2"). */
export const BackIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M9 14 4 9l5-5" />
    <path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5 5.5 5.5 0 0 1-5.5 5.5H11" />
  </Icon>
);

/** On a branch name: its copy on the remote is at the same commit (Lucide "cloud"). */
export const CloudIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z" />
  </Icon>
);

/** What moves when dragged by it (Lucide "grip-vertical"). */
export const GripIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <circle cx="9" cy="12" r="1" />
    <circle cx="9" cy="5" r="1" />
    <circle cx="9" cy="19" r="1" />
    <circle cx="15" cy="12" r="1" />
    <circle cx="15" cy="5" r="1" />
    <circle cx="15" cy="19" r="1" />
  </Icon>
);

/** Close (Lucide "x"). */
export const CloseIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M18 6 6 18" />
    <path d="m6 6 12 12" />
  </Icon>
);

/**
 * GitHub's mark, for links to GitHub only: never as a decoration or as part
 * of ClueDiff's own look. Copied unchanged from Octicons 19.43.0
 * ("mark-github-16", MIT, also in icons-LICENSE.txt). GitHub's rules
 * (https://brand.github.com/foundations/logo) allow it for a link, in its own
 * shape and in black or white: `--github-mark`, not the text's colour.
 */
export const GitHubIcon = ({ size = 16 }: IconProps) => (
  <svg
    className="icon github-mark"
    width={size}
    height={size}
    viewBox="0 0 16 16"
    fill="currentColor"
    aria-hidden="true"
    focusable="false"
  >
    <path d="M6.766 11.328c-2.063-.25-3.516-1.734-3.516-3.656 0-.781.281-1.625.75-2.188-.203-.515-.172-1.609.063-2.062.625-.078 1.468.25 1.968.703.594-.187 1.219-.281 1.985-.281.765 0 1.39.094 1.953.265.484-.437 1.344-.765 1.969-.687.218.422.25 1.515.046 2.047.5.593.766 1.39.766 2.203 0 1.922-1.453 3.375-3.547 3.64.531.344.89 1.094.89 1.954v1.625c0 .468.391.734.86.547C13.781 14.359 16 11.53 16 8.03 16 3.61 12.406 0 7.984 0 3.563 0 0 3.61 0 8.031a7.88 7.88 0 0 0 5.172 7.422c.422.156.828-.125.828-.547v-1.25c-.219.094-.5.156-.75.156-1.031 0-1.64-.562-2.078-1.609-.172-.422-.36-.672-.719-.719-.187-.015-.25-.093-.25-.187 0-.188.313-.328.625-.328.453 0 .844.281 1.25.86.313.452.64.655 1.031.655s.641-.14 1-.5c.266-.265.47-.5.657-.656" />
  </svg>
);
