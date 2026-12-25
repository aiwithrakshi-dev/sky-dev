import type { ReactNode } from "react";

/** Drawn for Sky-Dev. The button around an icon gives it its name. */
function Icon({ children }: { children: ReactNode }) {
  return (
    <svg viewBox="0 0 20 20" className="size-5 fill-current" aria-hidden="true">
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
