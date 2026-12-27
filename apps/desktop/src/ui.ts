export const card = "rounded-[14px] border border-line bg-surface p-4";

const press =
  "inline-flex h-8 shrink-0 items-center justify-center gap-2 rounded-[10px] px-3 text-sm font-medium transition-colors motion-reduce:transition-none disabled:opacity-50";

export const button = `${press} bg-primary text-on-primary hover:enabled:opacity-90`;

export const quietButton = `${press} border border-edge bg-quiet text-ink hover:enabled:bg-hover`;

/** Something that can be done as well, and that nobody has to do. */
export const ghostButton = `${press} text-soft hover:enabled:bg-hover hover:enabled:text-ink`;

/** The same with nothing but a sign on it. */
export const iconButton =
  "grid size-8 shrink-0 place-items-center rounded-[10px] text-soft transition-colors motion-reduce:transition-none hover:enabled:bg-hover hover:enabled:text-ink disabled:opacity-50";

/** It takes something away for good. */
export const dangerButton = `${press} bg-danger text-white hover:enabled:opacity-90`;

/** The only one on a page that has the rainbow around it. */
export const heroButton =
  "rainbow-edge inline-flex h-11 items-center justify-center rounded-[10px] border px-5 text-sm font-medium text-ink shadow-[-24px_12px_48px_rgb(251_146_60/0.28),0_16px_48px_rgb(244_114_182/0.28),24px_12px_48px_rgb(167_139_250/0.28)]";

/** A card above the agent. */
export const sheet =
  "my-1 rounded-[20px] border border-edge bg-surface p-4 shadow-lg shadow-black/25";

export const field =
  "h-9 rounded-[10px] border border-edge bg-surface px-3 text-sm text-ink placeholder:text-faint disabled:opacity-60";

/** A box to tick, which looks like a switch. */
export const tick = "switch";
/** One of several. */
export const dot = "dot-choice";

/** A button that is only words. */
export const link = "shrink-0 underline underline-offset-2 text-soft hover:text-ink";

export const muted = "text-faint";
export const good = "text-good";
export const bad = "text-bad";

/** Rows with a line between two of them. One that is empty takes no room. */
export const rows = "rows";

/** A text of somebody else that may be a whole letter. */
export const inFull = "overflow-y-auto wrap-break-word whitespace-pre-wrap";
