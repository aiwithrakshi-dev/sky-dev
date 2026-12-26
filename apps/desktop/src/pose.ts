import type { Task, Voice } from "./ipc";
import { isRunning } from "./task";

/** What the agent shows. Each can be told apart without colour and motion. */
export type Pose =
  | "sleeps"
  | "listens"
  | "deaf"
  | "thinks"
  | "speaks"
  | "works"
  | "asks"
  | "yourTurn"
  | "paused"
  | "wrong";

type VoiceNow = Pick<
  Voice,
  "awake" | "state" | "hearsName" | "held" | "speaking" | "thinking" | "problem"
>;
type TaskNow = Pick<Task, "phase" | "question" | "away">;

/**
 * What matters most comes first: what is wrong, then what waits for the user,
 * then what Sky-Dev does.
 */
export function poseOf(voice: VoiceNow, task: TaskNow): Pose {
  if (voice.awake && voice.problem) return "wrong";
  if (task.question) return "asks";
  if (task.phase === "paused") return "paused";
  if (task.phase === "yourTurn" || (task.phase === "working" && task.away)) return "yourTurn";
  if (task.phase === "working") return "works";
  if (voice.speaking) return "speaks";
  if (voice.thinking || voice.state === "understanding") return "thinks";
  if (!voice.awake && !voice.held) return "sleeps";
  return voice.state === "off" ? "deaf" : "listens";
}

/** Asleep and deaf: only a click or the talk shortcut wakes it. */
export const isStruck = (pose: Pose, { hearsName }: VoiceNow) =>
  pose === "deaf" || (pose === "sleeps" && !hearsName);

/**
 * The user could talk to it now, but it does not hear them. While it works,
 * thinks or speaks, it may have closed the microphone itself.
 */
export const isDeaf = (voice: VoiceNow, task: Pick<Task, "phase">) =>
  voice.awake && voice.state === "off" && !voice.speaking && !voice.thinking && !isRunning(task);

/** What it does, and what a click does then. Keep it in step with `click_orb`. */
const WORDS: Record<Pose, [string, string]> = {
  sleeps: ["is asleep", "Click to open it."],
  listens: ["is listening", "Click to close it."],
  deaf: ["does not hear you", "Click to close it."],
  thinks: ["is thinking", "Click to close it."],
  speaks: ["is speaking", "Click to make it stop."],
  works: ["is working", "Click to pause it."],
  asks: ["has a question", "Click to pause it."],
  yourTurn: ["waits for you", "Click when you have done it."],
  paused: ["is paused", "Click to go on."],
  wrong: ["cannot listen", "Click to try again."],
};

export function sentenceOf(pose: Pose, name: string) {
  const [state, click] = WORDS[pose];
  return { state: `${name} ${state}.`, click };
}
