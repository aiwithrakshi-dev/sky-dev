import type { Task, Voice } from "./ipc";
import { isHeld, isRunning } from "./task";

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
  | "wrong"
  | "done";

type VoiceNow = Pick<
  Voice,
  "awake" | "state" | "hearsName" | "held" | "speaking" | "thinking" | "problem"
>;
type TaskNow = Pick<Task, "phase" | "question" | "away">;

/** Whether trying once more could help, as in voice/mod.rs. The card says what else would. */
const isATry = ({ help }: NonNullable<Voice["problem"]>) =>
  help === "retry" || help === "microphone";

/**
 * What matters most comes first, as in `click_orb`: what waits for the user, then what a
 * task does, then what is wrong. A task can do without a microphone, but only a click
 * holds it then, or lets it go on.
 */
export function poseOf(voice: VoiceNow, task: TaskNow): Pose {
  if (task.question) return "asks";
  if (task.phase === "paused") return "paused";
  if (task.phase === "yourTurn" || (task.phase === "working" && task.away)) return "yourTurn";
  if (task.phase === "working") return "works";
  if (voice.awake && voice.problem && isATry(voice.problem)) return "wrong";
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
  done: ["is done", "Click to close it."],
};

type Clicked = Pick<Task, "phase" | "questionWaits" | "continuesAlone">;

export function sentenceOf(pose: Pose, name: string, task: Clicked) {
  const [state, usual] = WORDS[pose];
  let click = usual;
  if (pose === "asks" || pose === "paused") {
    // This one would go on by itself in a moment.
    if (task.phase === "paused" && task.continuesAlone) click = "Click to keep it paused.";
    else if (isHeld(task)) click = WORDS.paused[1];
  }
  return { state: `${name} ${state}.`, click };
}
