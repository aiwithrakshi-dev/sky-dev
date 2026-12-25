import type { Step, Task } from "./ipc";

export const isRunning = ({ phase }: Task) =>
  phase === "working" || phase === "yourTurn" || phase === "paused";

/** What the user hears or reads first about a step. */
export const wordsOf = ({ purpose, description }: Step) =>
  purpose.trim() === "" ? description : purpose;
