import { useCallback, useEffect, useState } from "react";

import type { Language, Task, Voice } from "./ipc";
import { isRunning, wordsOf } from "./task";

export interface Caption {
  kind: "warning" | "heard" | "said" | "done" | "failed" | "step" | "note";
  text: string;
}

/** As long as it takes to read it, in milliseconds. */
export const readingTime = (letters: number) => Math.min(30_000, 4000 + 60 * letters);

/** A guide and a preview have a card of their own, with their steps. */
export const hasSteps = ({ mode }: Task) => mode === "guide" || mode === "preview";

/** Which step it is at, or why it waits. */
function stepOf(task: Task, voice: Voice, language: Language) {
  if (task.question) return null;
  if (task.phase === "paused") {
    if (task.continuesAlone) return "Paused while you use the computer.";
    return voice.state === "off"
      ? "Paused. Click the agent to go on."
      : "Paused. Say “continue”, or click the agent.";
  }
  const latest = task.steps.at(-1);
  if (!latest) return task.activity;
  // Sky-Dev's own words for a step are English.
  return latest.deed && language === "english" ? latest.description : wordsOf(latest);
}

/** Everything there is to say right now, in the order in which it came. */
export function captionsOf(task: Task, voice: Voice, language: Language): Caption[] {
  const captions: Caption[] = [];
  const add = (kind: Caption["kind"], text: string | null | undefined) => {
    if (text != null && text.trim() !== "") captions.push({ kind, text });
  };
  const running = isRunning(task);
  const isOwn = !hasSteps(task);
  // What it was about is over then, and what they talk about now has nothing to do with it.
  const result = task.phase === "ended" && !task.isPast ? task.result : null;
  // What is read out stands in another card already, or in the line below.
  const elsewhere = [
    task.question?.text,
    result?.text,
    ...(running && !isOwn ? task.steps.map(wordsOf) : []),
  ];
  const isElsewhere = (said: string) =>
    elsewhere.some((text) => text !== undefined && text.trim() !== "" && said.includes(text));

  if (running && isOwn) add("warning", task.warning);
  add("heard", voice.heard);
  if (voice.said !== null && !isElsewhere(voice.said)) add("said", voice.said);
  if (result && isOwn) add(result.worked ? "done" : "failed", result.text);
  if (running && isOwn) add("step", stepOf(task, voice, language));
  add("note", voice.note);
  return captions;
}

const idOf = ({ kind, text }: Caption) => `${kind} ${text}`;

/**
 * The captions that are still to be seen. They go away once there was time to
 * read them, but not while they are held: because Sky-Dev speaks or thinks, or
 * because the pointer or the keyboard is on them.
 */
export function useCaptions(all: Caption[], awake: boolean, held: boolean) {
  const [gone, setGone] = useState<string[]>([]);
  const [isTouched, setIsTouched] = useState(false);
  const [before, setBefore] = useState({ awake, ids: "[]" });

  const ids = all.map(idOf);
  const key = JSON.stringify(ids);
  if (before.awake !== awake || before.ids !== key) {
    setBefore({ awake, ids: key });
    // Only what is still there has to be remembered. So the same words can be
    // said again.
    let left = gone.filter((id) => ids.includes(id));
    // Whoever closes it is done with what was there. A farewell came just now.
    if (before.awake && !awake && !held) left = [...left, ...(JSON.parse(before.ids) as string[])];
    setGone(left);
  }

  const shown = all.filter((caption) => !gone.includes(idOf(caption)));
  // Nothing says that the pointer has left something that is gone.
  if (shown.length === 0 && isTouched) setIsTouched(false);
  const letters = shown.reduce((sum, { text }) => sum + text.length, 0);
  const showing = JSON.stringify(shown.map(idOf));
  const waits = held || isTouched || shown.length === 0;
  useEffect(() => {
    if (waits) return;
    const timer = setTimeout(() => {
      const read = JSON.parse(showing) as string[];
      setGone((gone) => [...gone, ...read]);
    }, readingTime(letters));
    return () => {
      clearTimeout(timer);
    };
  }, [waits, showing, letters]);

  const touch = useCallback((isTouched: boolean) => {
    setIsTouched(isTouched);
  }, []);
  return { shown, touch };
}
