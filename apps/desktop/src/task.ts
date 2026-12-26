import type { Step, Task } from "./ipc";

export const isRunning = ({ phase }: Pick<Task, "phase">) =>
  phase === "working" || phase === "yourTurn" || phase === "paused";

/** Nothing happens until the user says so, and no time runs out. */
export const isHeld = ({ phase, questionWaits }: Pick<Task, "phase" | "questionWaits">) =>
  phase === "paused" || questionWaits;

/** The step that the user is to do, and what was explained just before it. */
export function currentStep({ steps }: Task) {
  const isStep = ({ deed }: Step) => deed !== null;
  const last = steps.findLastIndex(isStep);
  const before = steps.slice(0, Math.max(last, 0));
  return { explained: before.slice(before.findLastIndex(isStep) + 1), step: steps[last] };
}

/** What the user hears or reads first about a step. */
export const wordsOf = ({ purpose, description }: Step) =>
  purpose.trim() === "" ? description : purpose;
