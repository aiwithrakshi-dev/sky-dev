import { expect, test } from "vitest";

import type { Task, Voice } from "./ipc";
import { callOf, shortName } from "./name";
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
type TaskNow = Pick<Task, "phase" | "question" | "questionWaits" | "away" | "continuesAlone">;
const IDLE: TaskNow = {
  phase: "idle",
  question: null,
  questionWaits: false,
  away: false,
  continuesAlone: false,
};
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
  // Trying again would not help. What does is on the card, and a click closes it.
  ["deaf", { state: "off", problem: { text: "Choose one.", help: "settings" } }, {}],
  ["deaf", { state: "off", problem: { text: "Paste a key.", help: "voice" } }, {}],
  ["deaf", { state: "off", problem: { text: "Allow it.", help: "agree" } }, {}],
  ["wrong", { state: "off", problem: { text: "Not allowed.", help: "microphone" } }, {}],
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
  expect(sentenceOf("listens", "Jarvis", IDLE)).toEqual({
    state: "Jarvis is listening.",
    click: "Click to close it.",
  });
});

// The same moments as in agent/view.rs, where `after_a_click` decides it.
test.each<[string, string, Partial<TaskNow>]>([
  ["Click to pause it.", "a task works", { phase: "working" }],
  ["Click to go on.", "it is paused", { phase: "paused" }],
  ["Click to keep it paused.", "a preview waits", { phase: "paused", continuesAlone: true }],
  // It was so before the pause was over.
  ["Click to pause it.", "a preview works", { phase: "working", continuesAlone: true }],
  ["Click to pause it.", "a task asks", { phase: "working", question: QUESTION }],
  ["Click to go on.", "its question waits", { phase: "paused", question: QUESTION }],
  // A single step that was said, while no task runs.
  ["Click to pause it.", "a step asks", { question: QUESTION }],
  ["Click to go on.", "that one waits", { question: QUESTION, questionWaits: true }],
  ["Click when you have done it.", "it is their turn", { phase: "yourTurn" }],
])("says “%s” when %s", (click, _, part) => {
  const task = { ...IDLE, ...part };
  expect(sentenceOf(poseOf(VOICE, task), "Jarvis", task).click).toBe(click);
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

test.each([
  ["Hey Jarvis", "Hey Jarvis"],
  ["OK Nexus", "OK Nexus"],
  ["Nexus", "Hey Nexus"],
  // This is no greeting, but all of the name.
  ["Hello", "Hey Hello"],
  ["हे जार्विस", "हे जार्विस"],
  ["जार्विस", "हे जार्विस"],
  ["ಜಾರ್ವಿಸ್", "ಹೇ ಜಾರ್ವಿಸ್"],
])("calls it by its name %o with %o", (name, call) => {
  expect(callOf(name)).toBe(call);
});
