import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";

import type { DoctorStatus, Mark, PanelStatus, Task, Voice } from "./ipc";
import { Overlay } from "./Overlay";
import { Panel } from "./Panel";

const IDLE: Task = {
  mode: "control",
  phase: "idle",
  continuesAlone: false,
  request: "",
  activity: "",
  warning: null,
  steps: [],
  question: null,
  result: null,
};
const WORKING: Task = { ...IDLE, phase: "working", request: "Reply to Ana", activity: "Planning…" };
const NOTHING_MISSING: DoctorStatus = { permissions: [], blockedWindows: [] };
const QUIET: Voice = {
  state: "off",
  held: false,
  speaking: false,
  heard: null,
  note: null,
  problem: null,
};

/** Stands in for the core, and returns the commands that were called. */
function core(status: Partial<PanelStatus> = {}, commands: Record<string, () => unknown> = {}) {
  const calls: [string, unknown][] = [];
  const answer: PanelStatus = {
    task: IDLE,
    missing: null,
    receivers: ["Anthropic"],
    speech: "OpenAI",
    speechHere: false,
    voice: QUIET,
    shortcut: "Ctrl+Space",
    allowed: true,
    hears: true,
    mode: "control",
    caution: "dangerous",
    ...status,
  };
  mockWindows("panel");
  mockIPC(
    (command, args) => {
      calls.push([command, args]);
      if (command === "panel_status") return structuredClone(answer);
      if (command in commands) return commands[command]?.() ?? null;
      return command === "doctor_status" ? NOTHING_MISSING : null;
    },
    { shouldMockEvents: true },
  );
  const called = (command: string) => calls.some(([name]) => name === command);
  return { answer, calls, called };
}

// The test environment has no layout.
vi.stubGlobal(
  "ResizeObserver",
  class {
    observe() {}
    disconnect() {}
  },
);

const show = (task: Task) => act(() => emit("task", task));
/** What the core says about listening. */
const hear = (voice: Partial<Voice>) => act(() => emit("voice", { ...QUIET, ...voice }));
const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const type = (label: string, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
const box = () => screen.findByLabelText("What should Sky-Dev do?");

afterEach(async () => {
  vi.useRealTimers();
  cleanup();
  // The pages stop listening a moment after they are gone.
  await new Promise((done) => setTimeout(done));
  clearMocks();
});

test("is a single line until there is something to show", async () => {
  core();
  render(<Panel />);
  const line = await box();
  // The keyboard goes to the line a moment after it is there.
  await vi.waitFor(() => {
    expect(document.activeElement).toBe(line);
  });
  // No card under the pill: no steps, no question, no options.
  expect(screen.queryByRole("region")).toBeNull();
  expect(screen.queryByRole("radio")).toBeNull();
  expect(screen.getByRole("button", { name: "Play" })).toHaveProperty("disabled", true);
});

test("points to the settings while no model is chosen", async () => {
  const { called } = core({ missing: "Choose a Planner model first.", allowed: false });
  render(<Panel />);
  expect(await screen.findByText("Choose a Planner model first.")).toBeTruthy();
  type("What should Sky-Dev do?", "Reply to Ana");
  expect(screen.getByRole("button", { name: "Play" })).toHaveProperty("disabled", true);
  expect(screen.getByRole("button", { name: "Listen" })).toHaveProperty("disabled", true);
  press("Open Settings");
  expect(called("open_settings")).toBe(true);
});

test("asks for permission once, and then starts what was typed", async () => {
  const { answer, calls, called } = core(
    { allowed: false, mode: "preview", receivers: ["Anthropic", "OpenAI"] },
    {
      agree: () => {
        answer.allowed = true;
        answer.mode = "control";
      },
    },
  );
  render(<Panel />);
  expect(await screen.findByText(/Send what it sees to Anthropic and OpenAI/)).toBeTruthy();
  expect(screen.getByText(/only asks before it pays, deletes or sends/)).toBeTruthy();
  // The one permission is also for listening, and says who gets what is said.
  expect(screen.getByText(/What you say goes to OpenAI, which turns it into text\./)).toBeTruthy();
  expect(screen.getByRole("button", { name: "Listen" })).toHaveProperty("disabled", true);

  // Nothing starts before the user allows it.
  type("What should Sky-Dev do?", "Reply to Ana");
  press("Play");
  expect(await screen.findByText("Reply to Ana")).toBeTruthy();
  expect(called("start_task")).toBe(false);

  press("Allow");
  await vi.waitFor(() => {
    expect(calls).toContainEqual(["start_task", { text: "Reply to Ana", mode: "control" }]);
  });
  expect(screen.queryByRole("button", { name: "Allow" })).toBeNull();
});

test("starts a task with Enter, and changes it while it runs", async () => {
  const { calls, called } = core();
  render(<Panel />);
  const line = await box();
  fireEvent.change(line, { target: { value: "Reply to Ana" } });
  fireEvent.keyDown(line, { key: "Enter", shiftKey: true });
  expect(called("start_task")).toBe(false);
  await act(async () => {
    fireEvent.keyDown(line, { key: "Enter" });
    await Promise.resolve();
  });
  expect(calls).toContainEqual(["start_task", { text: "Reply to Ana", mode: "control" }]);

  await show(WORKING);
  expect(screen.getByText("Working")).toBeTruthy();
  type("Change the task", "Shorter");
  press("Send");
  expect(calls).toContainEqual(["tell_task", { text: "Shorter" }]);

  press("Pause");
  expect(called("pause_task")).toBe(true);
  await show({ ...WORKING, phase: "paused" });
  expect(screen.getByText("Paused")).toBeTruthy();
  expect(screen.getByText("Paused. Press Play to go on.")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Pause" })).toBeNull();
  press("Play");
  expect(called("continue_task")).toBe(true);
  press("Stop");
  expect(called("stop_task")).toBe(true);
});

test("Esc puts the pill away, but never while it works", async () => {
  const { called } = core();
  render(<Panel />);
  const line = await box();
  await show(WORKING);
  fireEvent.keyDown(screen.getByLabelText("Change the task"), { key: "Escape" });
  expect(called("hide_panel")).toBe(false);
  await show(IDLE);
  fireEvent.keyDown(line, { key: "Escape" });
  expect(called("hide_panel")).toBe(true);
});

test("shows the steps, their dangers and the result", async () => {
  core();
  render(<Panel />);
  await box();
  const caution = "Sky-Dev would ask you first, because this may send or publish something.";
  const steps = [
    { number: 1, description: "Open Mail", purpose: "To find it", caution: null },
    { number: 2, description: "Click the button “Send”", purpose: "To reply", caution },
  ];
  // While it acts, only the latest step is in the way.
  await show({ ...WORKING, steps });
  expect(screen.queryByRole("listitem")).toBeNull();
  expect(screen.getByText("Click the button “Send”")).toBeTruthy();
  press("Show steps (2)");
  expect(screen.getAllByRole("listitem")).toHaveLength(2);

  // In a preview, the steps are what it is about.
  cleanup();
  render(<Panel />);
  await box();
  await show({ ...WORKING, mode: "preview", steps });
  expect(screen.getAllByRole("listitem")).toHaveLength(2);
  expect(screen.getByText(caution)).toBeTruthy();
  await show({ ...WORKING, mode: "preview", phase: "paused", continuesAlone: true });
  expect(screen.getByText("Paused while you use the computer.")).toBeTruthy();

  const result = { worked: false, text: "Stopped." };
  const ended: Task = { ...IDLE, mode: "preview", phase: "ended", request: "Reply", result };
  await show(ended);
  expect(screen.getByText("Stopped.")).toBeTruthy();
  expect(screen.getByText("This was a preview. Nothing was changed.")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
  press("Clear");
  expect(screen.queryByText("Stopped.")).toBeNull();
});

test("the mode is chosen under Options, and follows the settings", async () => {
  const { answer, calls, called } = core();
  render(<Panel />);
  await box();
  press("Options");
  expect(screen.getByRole("radio", { name: "Control" })).toHaveProperty("checked", true);
  fireEvent.click(screen.getByRole("radio", { name: "Preview" }));
  // A task that is spoken works the same way.
  expect(calls).toContainEqual(["set_mode", { mode: "preview" }]);
  expect(screen.getByText(/Hold Ctrl\+Space while you speak/)).toBeTruthy();
  type("What should Sky-Dev do?", "Sort my files");
  press("Play");
  expect(calls).toContainEqual(["start_task", { text: "Sort my files", mode: "preview" }]);
  // The options make room for the task.
  expect(screen.queryByRole("radio")).toBeNull();

  press("Options");
  press("Settings");
  expect(called("open_settings")).toBe(true);
  // The user takes the permission back there.
  answer.allowed = false;
  fireEvent.focus(window);
  expect(await screen.findByRole("button", { name: "Allow" })).toBeTruthy();
  expect(screen.queryByRole("radio")).toBeNull();
});

test("a task that starts by voice puts the options away, as one that is typed does", async () => {
  core();
  render(<Panel />);
  await box();
  press("Options");
  expect(screen.getByRole("radio", { name: "Control" })).toBeTruthy();
  await show(WORKING);
  expect(screen.queryByRole("radio")).toBeNull();

  // While it works they can be opened, and stay open.
  press("Options");
  await show({ ...WORKING, activity: "Clicking…" });
  expect(screen.getByRole("radio", { name: "Control" })).toBeTruthy();
});

test("the microphone button turns listening on and off, and shows what it does", async () => {
  const { called } = core();
  render(<Panel />);
  await box();
  press("Listen");
  expect(called("listen")).toBe(true);

  await hear({ state: "starting" });
  expect(screen.getByText("Starting")).toBeTruthy();
  await hear({ state: "listening" });
  expect(screen.getByText("Listening")).toBeTruthy();
  expect(screen.getByPlaceholderText("Say or type what Sky-Dev should do")).toBeTruthy();
  await hear({ state: "hearing", held: true });
  expect(screen.getByText("Hearing you")).toBeTruthy();
  await hear({ state: "understanding" });
  expect(screen.getByText("Understanding")).toBeTruthy();

  // The ring around the button moves with the sound.
  const button = screen.getByRole("button", { name: "Stop listening" });
  const ring = () => button.querySelector<HTMLElement>("[aria-hidden]")?.style.transform;
  await act(() => emit("voice-level", 0.8));
  expect(ring()).toBe("scale(1.1)");
  await act(() => emit("voice-level", 0.2));
  expect(ring()).toBe("scale(0.6)");

  fireEvent.click(button);
  expect(called("stop_listening")).toBe(true);
  await hear({});
  expect(screen.getByRole("button", { name: "Listen" })).toBeTruthy();
  expect(screen.queryByText("Understanding")).toBeNull();
});

test("shows that it speaks, and stops speaking when told to", async () => {
  const { called } = core();
  render(<Panel />);
  await box();
  expect(screen.queryByRole("button", { name: "Stop speaking" })).toBeNull();

  // Its own voice comes before listening: it does not listen over it.
  await hear({ state: "listening", speaking: true });
  expect(screen.getByText("Speaking")).toBeTruthy();
  expect(screen.queryByText("Listening")).toBeNull();
  press("Stop speaking");
  expect(called("stop_speaking")).toBe(true);
  await hear({ state: "listening" });
  expect(screen.queryByText("Speaking")).toBeNull();
  expect(screen.getByText("Listening")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Stop speaking" })).toBeNull();

  // A question that is read out is still a question first.
  await hear({ speaking: true });
  await show({ ...WORKING, question: { id: 7, text: "Which Anna?", permission: null } });
  expect(screen.getByText("Needs you")).toBeTruthy();
  expect(screen.queryByText("Speaking")).toBeNull();
  expect(screen.getByRole("button", { name: "Stop speaking" })).toBeTruthy();
});

test("typing a request ends listening for one, but not for “stop” during a task", async () => {
  const { calls } = core();
  const stopped = () => calls.filter(([name]) => name === "stop_listening").length;
  render(<Panel />);
  await box();
  await hear({ state: "listening" });
  type("What should Sky-Dev do?", "R");
  expect(stopped()).toBe(1);
  type("What should Sky-Dev do?", "Re");
  expect(stopped()).toBe(1);

  type("What should Sky-Dev do?", "");
  await show(WORKING);
  // While it works, the bar says so, and the button says that it listens.
  expect(screen.getByText("Working")).toBeTruthy();
  expect(screen.queryByText("Listening")).toBeNull();
  expect(screen.getByRole("button", { name: "Stop listening" })).toBeTruthy();
  type("Change the task", "Shorter");
  expect(stopped()).toBe(1);
});

test("shows what it heard when it did not simply do it", async () => {
  core();
  render(<Panel />);
  await box();
  const note = "Say a little more, or hold Ctrl+Space while you speak.";
  await hear({ state: "listening", heard: "Open", note });
  expect(screen.getByText("“Open”")).toBeTruthy();
  expect(screen.getByText(note)).toBeTruthy();
  await hear({ state: "hearing" });
  expect(screen.queryByText(note)).toBeNull();
});

test("says why it cannot listen, and offers what helps", async () => {
  const { calls, called } = core(
    {},
    { request_permission: () => "Open the sound settings yourself, then try again." },
  );
  render(<Panel />);
  await box();
  await hear({ problem: { text: "Sky-Dev found no microphone.", help: "retry" } });
  expect(screen.getByRole("alert").textContent).toBe("Sky-Dev found no microphone.");
  press("Try again");
  expect(called("listen")).toBe(true);

  await hear({ problem: { text: "Choose a Transcriber model first.", help: "settings" } });
  press("Open Settings");
  expect(called("open_settings")).toBe(true);

  await hear({
    problem: { text: "The system keeps the microphone from Sky-Dev.", help: "microphone" },
  });
  press("Open microphone settings");
  expect(calls).toContainEqual(["request_permission", { permission: "microphone" }]);
  expect(await screen.findByText(/Open the sound settings yourself/)).toBeTruthy();

  press("Not now");
  expect(called("stop_listening")).toBe(true);
});

test("asks once before it listens, if it was allowed before it could hear", async () => {
  const { calls } = core({ hears: false });
  const names = () => calls.map(([name]) => name);
  render(<Panel />);
  await box();
  // Nothing is asked until the user wants to talk.
  expect(screen.queryByText("Let Sky-Dev listen?")).toBeNull();
  await hear({ problem: { text: "Sky-Dev may not listen yet. Allow it first.", help: "agree" } });
  expect(screen.getByText("Let Sky-Dev listen?")).toBeTruthy();
  expect(screen.getByText(/What you say goes to OpenAI, which turns it into text\./)).toBeTruthy();

  press("Allow listening");
  await vi.waitFor(() => {
    expect(names()).toContain("listen");
  });
  expect(calls).toContainEqual(["allow_microphone", { allowed: true }]);
  expect(names().indexOf("allow_microphone")).toBeLessThan(names().indexOf("listen"));
});

test("says that the sound stays here when this computer turns speech into text", async () => {
  core({ allowed: false, hears: false, speech: null, speechHere: true });
  render(<Panel />);
  await screen.findByText(/Allow Sky-Dev to use this computer/);
  expect(screen.getByText(/so the sound does not leave it\./)).toBeTruthy();
  // The text is part of what the planner gets.
  expect(screen.getByText(/What you ask aloud, as text/)).toBeTruthy();
  expect(screen.queryByText(/What you say goes to/)).toBeNull();
});

test("without the first permission, the card for that one asks about listening too", async () => {
  core({ allowed: false, hears: false, mode: "preview" });
  render(<Panel />);
  await box();
  await hear({ problem: { text: "Sky-Dev may not listen yet. Allow it first.", help: "agree" } });
  expect(screen.queryByText("Let Sky-Dev listen?")).toBeNull();
  expect(screen.getByText("Hear you")).toBeTruthy();
  expect(screen.getAllByRole("button", { name: /^Allow/ })).toHaveLength(1);
});

test("lists what the system still has to allow", async () => {
  const permissions: DoctorStatus["permissions"] = [
    { permission: "screenRecording", access: "granted", required: true },
    { permission: "accessibility", access: "denied", required: true },
    { permission: "microphone", access: "notAsked", required: false },
  ];
  const { calls } = core(
    {},
    { doctor_status: () => ({ permissions, blockedWindows: [] }), request_permission: () => null },
  );
  render(<Panel />);
  fireEvent.click(await screen.findByRole("button", { name: "Allow Accessibility" }));
  expect(calls).toContainEqual(["request_permission", { permission: "accessibility" }]);
  expect(screen.queryByRole("button", { name: "Allow Screen Recording" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Allow Microphone" })).toBeNull();
});

test("answers a question", async () => {
  const { calls } = core();
  render(<Panel />);
  await box();
  await show({ ...WORKING, question: { id: 7, text: "Which Ana?", permission: null } });
  expect(screen.getByText("Needs you")).toBeTruthy();
  type("Your answer", "Ana Ruiz");
  press("Answer");
  expect(calls).toContainEqual(["answer", { id: 7, text: "Ana Ruiz" }]);
  press("Skip");
  expect(calls).toContainEqual(["answer", { id: 7, text: null }]);
});

test("asks about a single step that was said, while no task runs", async () => {
  const { calls } = core();
  render(<Panel />);
  await box();
  await hear({ state: "listening" });
  expect(screen.getByText("Listening")).toBeTruthy();
  const permission = { reason: "this may close something", seconds: 30 };
  await show({ ...IDLE, question: { id: 9, text: "Press alt+f4 in Notepad", permission } });
  expect(screen.getByText("Needs you")).toBeTruthy();
  expect(screen.queryByText("Listening")).toBeNull();
  expect(screen.getByRole("alertdialog").textContent).toContain("Press alt+f4 in Notepad");
  // There is no task to pause or stop, only a question to answer.
  expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
  press("Allow once");
  expect(calls).toContainEqual(["answer", { id: 9, text: "yes" }]);

  await show(IDLE);
  expect(screen.queryByRole("alertdialog")).toBeNull();
  await hear({
    state: "listening",
    heard: "close the window",
    note: "Done: Press alt+f4 in Notepad.",
  });
  expect(screen.getByText("“close the window”")).toBeTruthy();
  expect(screen.getByText("Done: Press alt+f4 in Notepad.")).toBeTruthy();
});

test("asks for permission with a time limit, and nothing is allowed by accident", async () => {
  const { calls } = core();
  render(<Panel />);
  const line = await box();
  vi.useFakeTimers();
  const permission = { reason: "this may cost money", seconds: 30 };
  await show({ ...WORKING, question: { id: 8, text: "Click “Buy now”", permission } });
  expect(screen.getByRole("alertdialog").textContent).toContain("because this may cost money");
  // The card must not take the keyboard: Enter would then answer it.
  expect(document.activeElement).toBe(line);
  await act(() => vi.advanceTimersByTimeAsync(5000));
  expect(screen.getByText("No answer in 25 seconds means no.")).toBeTruthy();

  press("Do not allow");
  expect(calls).toContainEqual(["answer", { id: 8, text: null }]);
  press("Allow once");
  expect(calls).toContainEqual(["answer", { id: 8, text: "yes" }]);
});

test("the overlay marks a place, and clears it again", async () => {
  const { called } = core();
  render(<Overlay />);
  await vi.waitFor(() => {
    expect(called("overlay_painted")).toBe(true);
  });
  const outline = { x: 10, y: 20, width: 30, height: 40 };
  const mark: Mark = { x: 25, y: 40, outline, text: "Click the button “Send”" };
  await act(() => emit("mark", mark));
  expect(screen.getByText("Click the button “Send”").parentElement?.style.left).toBe("25px");
  await act(() => emit("mark", null));
  expect(screen.queryByText("Click the button “Send”")).toBeNull();
});
