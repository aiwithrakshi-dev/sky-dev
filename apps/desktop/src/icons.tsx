import type { ReactNode } from "react";

/** Drawn for Sky-Dev. The button around an icon gives it its name. */
function Icon({ children }: { children: ReactNode }) {
  return (
    <svg viewBox="0 0 20 20" className="size-5 fill-current" aria-hidden="true">
      {children}
    </svg>
  );
}

export const PlayIcon = () => (
  <Icon>
    <path d="M6 3.8v12.4c0 .8.9 1.2 1.5.8l9-6.2c.6-.4.6-1.2 0-1.6l-9-6.2C6.9 2.6 6 3 6 3.800Z" />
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
    <rect x="4" y="4" width="12" height="12" rx="1.5" />
  </Icon>
);

export const SettingsIcon = () => (
  <Icon>
    <rect x="3" y="5" width="14" height="1.6" rx=".8" />
    <rect x="3" y="13.4" width="14" height="1.6" rx=".8" />
    <circle cx="13" cy="5.8" r="2.4" />
    <circle cx="7" cy="14.2" r="2.4" />
  </Icon>
);

export const CloseIcon = () => (
  <Icon>
    <path
      d="M5 5l10 10M15 5L5 15"
      className="fill-none stroke-current"
      strokeWidth="1.8"
      strokeLinecap="round"
    />
  </Icon>
);
