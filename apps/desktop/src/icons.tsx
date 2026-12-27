import type { ReactNode } from "react";

import type { Deed } from "./ipc";

/** Drawn for Sky-Dev. What is around an icon says what it means. */
function Icon({ size = "size-5", children }: { size?: string; children: ReactNode }) {
  return (
    <svg viewBox="0 0 20 20" className={`${size} shrink-0 fill-current`} aria-hidden="true">
      {children}
    </svg>
  );
}

const LINE = {
  className: "fill-none stroke-current",
  strokeWidth: 1.8,
  strokeLinecap: "round",
} as const;

/** Sky-Dev's own mark: a horizon with a sun above it. */
export const MarkIcon = () => (
  <Icon>
    <path d="M3.5 16.5a6.5 6.5 0 0 1 13 0" {...LINE} strokeWidth={2.2} />
    <circle cx="10" cy="4.8" r="2.1" />
  </Icon>
);

export const PlayIcon = () => (
  <Icon>
    <path d="M6.5 3.8v12.4c0 .8.9 1.2 1.5.8l9-6.2c.6-.4.6-1.2 0-1.6l-9-6.2c-.6-.4-1.5 0-1.5.8Z" />
  </Icon>
);

export const PauseIcon = () => (
  <Icon>
    <rect x="4.5" y="3.5" width="4" height="13" rx="1" />
    <rect x="11.5" y="3.5" width="4" height="13" rx="1" />
  </Icon>
);

export const StopIcon = () => (
  <Icon>
    <rect x="4.5" y="4.5" width="11" height="11" rx="2" />
  </Icon>
);

export const SendIcon = () => (
  <Icon>
    <path d="M10 16V4.5M5 9l5-5 5 5" {...LINE} strokeLinejoin="round" />
  </Icon>
);

export const CloseIcon = () => (
  <Icon>
    <path d="M5.5 5.5l9 9M14.5 5.5l-9 9" {...LINE} />
  </Icon>
);

export const CheckIcon = () => (
  <Icon>
    <path d="M4.5 10.5l3.5 3.5 7.5-8" {...LINE} strokeWidth={2} strokeLinejoin="round" />
  </Icon>
);

/** A loudspeaker that is being turned off. */
export const QuietIcon = () => (
  <Icon>
    <path d="M3 7.8v4.4c0 .4.3.8.8.8h2.4l3.5 2.9c.5.4 1.3 0 1.3-.6V4.7c0-.6-.8-1-1.3-.6L6.2 7H3.8c-.5 0-.8.4-.8.8Z" />
    <path d="M13.6 8l3.9 4M17.5 8l-3.9 4" {...LINE} />
  </Icon>
);

export const MicIcon = () => (
  <Icon>
    <rect x="7.5" y="2.5" width="5" height="9" rx="2.5" />
    <path d="M4.8 9.5a5.2 5.2 0 0 0 10.4 0M10 14.7v2.8" {...LINE} />
  </Icon>
);

/** A mouse, seen from above. */
const MOUSE = <rect x="5" y="2" width="10" height="16" rx="5" {...LINE} />;
const LEFT_BUTTON = <path d="M10 2.4V9H5.4V7A4.6 4.6 0 0 1 10 2.4Z" />;
const RIGHT_BUTTON = <path d="M10 2.4V9h4.6V7A4.6 4.6 0 0 0 10 2.4Z" />;

const DEEDS: Record<Deed, ReactNode> = {
  click: (
    <>
      {MOUSE}
      {LEFT_BUTTON}
    </>
  ),
  // The words beside it say "2×".
  doubleClick: (
    <>
      {MOUSE}
      {LEFT_BUTTON}
    </>
  ),
  rightClick: (
    <>
      {MOUSE}
      {RIGHT_BUTTON}
    </>
  ),
  drag: (
    <>
      <circle cx="4.5" cy="10" r="2.2" />
      <path d="M8.5 10h8M13 6l4 4-4 4" {...LINE} strokeLinejoin="round" />
    </>
  ),
  scroll: (
    <>
      {MOUSE}
      <path d="M10 6v3" {...LINE} strokeWidth={2.4} />
      <path d="M8 12.5l2 2 2-2" {...LINE} strokeWidth={1.5} strokeLinejoin="round" />
    </>
  ),
  type: (
    <path
      d="M10 4v12M7.5 3.2c1.4 0 2.5.3 2.5 1.3 0-1 1.1-1.3 2.5-1.3M7.5 16.8c1.4 0 2.5-.3 2.5-1.3 0 1 1.1 1.3 2.5 1.3"
      {...LINE}
    />
  ),
  press: (
    <>
      <rect x="2" y="5" width="16" height="10.5" rx="2" {...LINE} />
      <path d="M5.5 8.4h.01M8.5 8.4h.01M11.5 8.4h.01M14.5 8.4h.01M7 12.2h6" {...LINE} />
    </>
  ),
  open: (
    <>
      <rect x="2.5" y="3.5" width="15" height="13" rx="2" {...LINE} />
      <path d="M2.5 7.5h15" {...LINE} />
    </>
  ),
};

/** What there is to do, for everyone who does not read English. */
export const DeedIcon = ({ deed }: { deed: Deed }) => (
  <span className="inline-flex shrink-0 items-center gap-0.5 text-teal-700 dark:text-teal-400">
    <Icon size="size-4">{DEEDS[deed]}</Icon>
    {deed === "doubleClick" && (
      <span aria-hidden="true" className="text-xs font-semibold">
        2×
      </span>
    )}
  </span>
);
