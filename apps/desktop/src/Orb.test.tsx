import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { act, cleanup, createEvent, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

import { drawOrb } from "./drawOrb";
import type { OrbStatus, Task, Voice } from "./ipc";
import type { Moment } from "./motion";
import { Orb } from "./Orb";

vi.mock("./drawOrb", () => ({ SIZE: 168, drawOrb: vi.fn() }));

const NO_USE = {
  requests: 0,
  inputTokens: 0,
  outputTokens: 0,
  nanodollars: 0,
  unpricedRequests: 0,
};
const IDLE: Task = {
  mode: "control",
  phase: "idle",
  continuesAlone: false,
  away: false,
  request: "",
  wish: "",
  activity: "",
  warning: null,
  steps: [],
  question: null,
  questionWaits: false,
  result: null,
  used: NO_USE,
  isPast: false,
  marks: false,
};
const ASLEEP: Voice = {
  awake: false,
  state: "off",
  hearsName: true,
  held: false,
  speaking: false,
  thinking: false,
  locked: false,
  heard: null,
  said: null,
  note: null,
  problem: null,
};
const LISTENING: Voice = { ...ASLEEP, awake: true, state: "listening" };

let calls: string[];
let status: OrbStatus;
let calm: boolean;

beforeEach(() => {
  vi.useFakeTimers();
  calls = [];
  calm = false;
  status = { name: "Jarvis", big: false, voice: ASLEEP, task: IDLE };
  mockWindows("orb");
  mockIPC(
    (command) => {
      calls.push(command);
      return command === "orb_status" ? structuredClone(status) : null;
    },
    { shouldMockEvents: true },
  );
  vi.stubGlobal("matchMedia", () => ({
    matches: calm,
    addEventListener: () => {},
    removeEventListener: () => {},
  }));
  // The test environment cannot draw.
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({} as never);
  vi.mocked(drawOrb).mockClear();
});

afterEach(async () => {
  cleanup();
  await vi.runOnlyPendingTimersAsync();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  clearMocks();
});

const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
const tell = async (event: string, payload: unknown) => {
  await act(() => emit(event, payload));
};
const open = async () => {
  render(<Orb />);
  // First the core answers, and then there is something to draw.
  await wait(0);
  await wait(1000);
};
const button = () => screen.getByRole("button");
/** How many pictures were drawn in a while. */
const pictures = async (ms: number) => {
  const before = vi.mocked(drawOrb).mock.calls.length;
  await wait(ms);
  return vi.mocked(drawOrb).mock.calls.length - before;
};
/** The same while the core tells again and again how loud somebody is. */
const picturesWhile = async (event: "voice-level" | "speech-level", level: number) => {
  let count = 0;
  for (let told = 0; told < 20; told++) {
    await tell(event, level);
    count += await pictures(60);
  }
  return count;
};
const lastMoment = () => vi.mocked(drawOrb).mock.lastCall?.[1] as Moment;

test("says what it does and what a click does", async () => {
  await open();
  expect(button().getAttribute("aria-label")).toBe("Jarvis is asleep. Click to open it.");
  expect(screen.getByRole("status").textContent).toBe("Jarvis is asleep.");
  fireEvent.click(button());
  expect(calls).toContain("click_orb");

  await tell("voice", LISTENING);
  expect(screen.getByRole("status").textContent).toBe("Jarvis is listening.");
  await tell("task", { ...IDLE, phase: "paused" });
  expect(button().getAttribute("aria-label")).toBe("Jarvis is paused. Click to go on.");
  await tell("task", { ...IDLE, phase: "paused", continuesAlone: true });
  expect(button().getAttribute("aria-label")).toBe("Jarvis is paused. Click to keep it paused.");
});

test("a click holds a task and lets it go on, also if the microphone cannot be opened", async () => {
  const problem = { text: "Sky-Dev found no microphone.", help: "retry" } as const;
  status.voice = { ...LISTENING, state: "off", problem };
  await open();
  const says = () => button().getAttribute("aria-label");
  expect(says()).toBe("Jarvis cannot listen. Click to try again.");
  await tell("task", { ...IDLE, phase: "working" });
  expect(says()).toBe("Jarvis is working. Click to pause it.");
  await tell("task", { ...IDLE, phase: "paused" });
  expect(says()).toBe("Jarvis is paused. Click to go on.");
  await tell("task", { ...IDLE, phase: "ended" });
  expect(says()).toBe("Jarvis cannot listen. Click to try again.");
});

test("two quick clicks are one, or the second would close it again", async () => {
  await open();
  fireEvent.click(button(), { detail: 1 });
  fireEvent.click(button(), { detail: 2 });
  expect(calls.filter((command) => command === "click_orb")).toHaveLength(1);
});

test("a right click opens the menu of the system and not the one of the page", async () => {
  await open();
  const event = createEvent.contextMenu(button());
  fireEvent(button(), event);
  expect(event.defaultPrevented).toBe(true);
  expect(calls).toContain("open_orb_menu");
});

test("draws nothing while nothing changes", async () => {
  await open();
  expect(await pictures(5000)).toBe(0);
  // Awake, its lights turn slowly. Asleep again, it costs nothing.
  await tell("voice", LISTENING);
  expect(await pictures(1000)).toBeGreaterThan(10);
  await tell("voice", status.voice);
  await wait(1000);
  expect(await pictures(5000)).toBe(0);
});

test("draws nothing for a loudness that changes nothing", async () => {
  await open();
  await tell("voice", LISTENING);
  await wait(1000);
  // Somebody talks, or it reads something out. These poses show neither.
  const question = { id: 1, text: "Which Ana?", permission: null, theirs: null, budget: null };
  for (const part of [
    { phase: "yourTurn" },
    { phase: "paused" },
    { phase: "working", question },
  ] as Partial<Task>[]) {
    await tell("task", { ...IDLE, ...part });
    await wait(1000);
    expect(await picturesWhile("voice-level", 0.7), part.phase).toBe(0);
    expect(await picturesWhile("speech-level", 0.7), part.phase).toBe(0);
  }
});

test("draws about 30 pictures a second for slow motion, and none while it is hidden", async () => {
  await open();
  await tell("voice", { ...LISTENING, thinking: true });
  await wait(1000);
  const slow = await pictures(1000);
  expect(slow).toBeGreaterThan(24);
  expect(slow).toBeLessThan(35);
  await tell("orb-seen", false);
  expect(await pictures(2000)).toBe(0);
  await tell("voice", { ...LISTENING, speaking: true });
  await tell("speech-level", 0.7);
  expect(await pictures(2000)).toBe(0);
  await tell("orb-seen", true);
  expect(await pictures(1000)).toBeGreaterThan(24);
});

test("grows and shrinks with its window, and the button with it", async () => {
  await open();
  expect(lastMoment().place).toEqual({ middle: 36, radius: 28 });
  expect(button().className).toContain("size-14");
  // Somebody has given it another name since.
  status.name = "Veda";
  await tell("orb-size", { big: true, ms: 300 });
  await wait(100);
  expect(lastMoment().place.radius).toBeGreaterThan(28);
  expect(lastMoment().place.radius).toBeLessThan(60);
  await wait(300);
  expect(lastMoment().place).toEqual({ middle: 84, radius: 60 });
  expect(button().className).toContain("size-30");
  expect(button().getAttribute("aria-label")).toContain("Veda");
});

test("moves with the loudness of the user, and does not jump after a quiet while", async () => {
  status.voice = LISTENING;
  await open();
  await wait(5000);
  const loud = () => lastMoment().look.loud;
  expect(loud()).toBe(0);
  await tell("voice-level", 0.7);
  await wait(20);
  expect(loud()).toBeGreaterThan(0);
  expect(loud()).toBeLessThan(0.5);
  await wait(200);
  expect(loud()).toBeGreaterThan(0.7);
});

test("with less motion it only changes from one picture to the next", async () => {
  calm = true;
  await open();
  await tell("voice", { ...LISTENING, thinking: true });
  expect(await pictures(3000)).toBeLessThan(3);
  await tell("voice", LISTENING);
  await wait(1000);
  expect(await picturesWhile("voice-level", 0.7)).toBe(0);
});
