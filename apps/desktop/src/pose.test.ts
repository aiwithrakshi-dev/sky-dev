import { expect, test } from "vitest";

import type { Task, Voice } from "./ipc";
import { shortName } from "./name";
import { isDeaf, isStruck, poseOf, sentenceOf, type Pose } from "./pose";

const VOICE: Voice = {
  awake: true,
  state: "listening",
  hearsName: true,
  held: false,
  speaking: false,
  thinking: false,
  heard: null,
  said: null,
  note: null,
  problem: null,
};
type TaskNow = Pick<Task, "phase" | "question" | "away">;
const IDLE: TaskNow = { phase: "idle", question: null, away: false };
const QUESTION = { id: 1, text: "Which Ana?", permission: null, theirs: null, budget: null };
const problem = { text: "There is no microphone.", help: "retry" } as const;

test.each<[Pose, Partial<Voice>, Partial<TaskNow>]>([
  // Each line also has what would show if the first did not come first.
  ["wrong", { problem, speaking: true }, { question: QUESTION, phase: "paused" }],
  ["asks", { speaking: true }, { question: QUESTION, phase: "paused" }],
  ["paused", { speaking: true }, { phase: "paused", away: true }],
  ["yourTurn", { speaking: true }, { phase: "yourTurn" }],
  ["yourTurn", { speaking: true }, { phase: "working", away: true }],
  ["works", { speaking: true, thinking: true }, { phase: "working" }],
  ["speaks", { speaking: true, thinking: true }, {}],
  ["thinks", { thinking: true, state: "off" }, {}],
  ["thinks", { state: "understanding" }, { phase: "ended" }],
  ["listens", { state: "hearing" }, {}],
  ["listens", { state: "starting" }, {}],
  ["deaf", { state: "off" }, {}],
  ["sleeps", { awake: false, state: "off" }, {}],
  // Nobody has asked for anything, so nothing is wrong for them.
  ["sleeps", { awake: false, state: "off", problem }, {}],
  // The talk shortcut works while it sleeps.
  ["listens", { awake: false, held: true }, {}],
  ["works", { awake: false }, { phase: "working" }],
])("shows that it %s when %o and %o", (pose, voice, task) => {
  expect(poseOf({ ...VOICE, ...voice }, { ...IDLE, ...task })).toBe(pose);
});

test("a line says that it does not hear", () => {
  expect(isStruck("sleeps", VOICE)).toBe(false);
  expect(isStruck("sleeps", { ...VOICE, hearsName: false })).toBe(true);
  expect(isStruck("deaf", VOICE)).toBe(true);
  expect(isStruck("paused", { ...VOICE, hearsName: false })).toBe(false);
});

test("is deaf only when the user could talk to it", () => {
  const off: Voice = { ...VOICE, state: "off" };
  expect(isDeaf(off, IDLE)).toBe(true);
  expect(isDeaf(VOICE, IDLE)).toBe(false);
  expect(isDeaf({ ...off, awake: false }, IDLE)).toBe(false);
  expect(isDeaf({ ...off, speaking: true }, IDLE)).toBe(false);
  expect(isDeaf({ ...off, thinking: true }, IDLE)).toBe(false);
  expect(isDeaf(off, { phase: "working" })).toBe(false);
});

test("says what it does, and what a click does", () => {
  expect(sentenceOf("listens", "Jarvis")).toEqual({
    state: "Jarvis is listening.",
    click: "Click to close it.",
  });
});

test.each([
  ["Hey Jarvis", "Jarvis"],
  ["hey, Nexus", "Nexus"],
  ["Veda", "Veda"],
  // Then it is the name.
  ["Hello", "Hello"],
  ["हे शक्ति", "शक्ति"],
  ["ಹೇ ರಾಜು", "ರಾಜು"],
  ["Hey Mister Friday", "Mister Friday"],
  ["  ", "Sky-Dev"],
  ["", "Sky-Dev"],
])("calls %o %o", (name, short) => {
  expect(shortName(name)).toBe(short);
});
