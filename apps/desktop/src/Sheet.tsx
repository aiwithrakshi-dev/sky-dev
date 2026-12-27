import { createContext, use, type ComponentProps, type ReactNode } from "react";

import type { Task, Voice } from "./ipc";
import { Chip, type Hue } from "./kit";
import { modeOf } from "./modes";
import { isRunning } from "./task";

export interface State {
  hue: Hue;
  label: string;
}

/** What the user calls it. It stands at the top of every card. */
export const AgentName = createContext("Sky-Dev");

/** Whose model plans its steps. */
export const Planner = createContext<string | null>(null);

/** What it does right now, in one or two words. The agent below shows the same. */
export function stateOf(task: Task, voice: Voice): State {
  if (task.question) return { hue: "amber", label: "Needs you" };
  if (task.phase === "paused") return { hue: "amber", label: "Paused" };
  if (isRunning(task)) {
    const mode = modeOf(task.mode);
    return { hue: mode?.hue ?? "indigo", label: mode?.name ?? "Working" };
  }
  if (voice.speaking) return { hue: "orange", label: "Speaking" };
  if (voice.thinking || voice.state === "understanding")
    return { hue: "indigo", label: "Thinking" };
  if (task.phase === "ended" && task.result && !task.isPast)
    return task.result.worked
      ? { hue: "emerald", label: "Done" }
      : { hue: "red", label: "Stopped" };
  if (voice.state === "listening" || voice.state === "hearing")
    return { hue: "pink", label: "Listening" };
  return { hue: "emerald", label: "Ready" };
}

/** It hears somebody. */
const Wave = () => (
  <span className="flex h-3 items-center gap-0.5">
    {["wave-1", "wave-2", "wave-3", "wave-4"].map((bar) => (
      <span key={bar} className={`wave ${bar}`} />
    ))}
  </span>
);

interface Props extends ComponentProps<"section"> {
  state: State;
  /** Stands beside the state, such as the number of a step. */
  aside?: ReactNode;
  /** A hint below a line. Screen readers do not say it anew with every card. */
  footer?: ReactNode;
  children: ReactNode;
}

/** A card above the agent: who speaks, what it does, and then what it is about. */
export function Sheet({ state, aside, footer, children, className = "", ...rest }: Props) {
  const name = use(AgentName);
  const planner = use(Planner);
  return (
    <section
      {...rest}
      className={`my-1 rounded-[20px] border border-edge bg-surface shadow-lg shadow-black/25 ${className}`}
    >
      <div
        // Its agent says the same to screen readers.
        aria-hidden="true"
        className="flex h-11 items-center gap-2 border-b border-line px-4"
      >
        <span className="rainbow-dot size-2.5 shrink-0 rounded-full" />
        <span className="min-w-0 flex-1 truncate">
          <span className="font-medium">{name}</span>
          {planner !== null && <span className="ml-2 text-xs text-faint">{planner} · planner</span>}
        </span>
        {aside !== undefined && (
          <span className="font-mono text-[11px] text-faint tabular-nums">{aside}</span>
        )}
        <Chip hue={state.hue} {...(state.label === "Listening" ? { sign: <Wave /> } : {})}>
          {state.label}
        </Chip>
      </div>
      <div className="px-4 py-3.5">{children}</div>
      {footer !== undefined && (
        <div
          aria-hidden="true"
          className="flex min-h-10 flex-wrap items-center gap-2 border-t border-line px-4 py-2 text-xs text-faint"
        >
          {footer}
        </div>
      )}
    </section>
  );
}
