import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";

import { ClearMarks } from "./ClearMarks";
import type {
  Choices,
  DoctorStatus,
  Drawing,
  Mark,
  PanelStatus,
  Step,
  Task,
  Update,
  Voice,
} from "./ipc";
import { Overlay } from "./Overlay";
import { Panel } from "./Panel";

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
  result: null,
  marks: false,
  below: false,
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

const CHOICES: Choices = {
  instructions: "",
  pace: "normal",
  mostSteps: 40,
  mostMinutes: 10,
  pictureSize: 1280,
  hiddenApps: [],
  onlyApp: null,
  keepsHistory: true,
  keepsPictures: false,
  budgetCents: null,
  looksForUpdates: true,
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
    update: null,
    allowed: true,
    hears: true,
    mode: "control",
    caution: "dangerous",
    ...CHOICES,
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
  expect(screen.getByText(/only asks before dangerous steps, such as paying/)).toBeTruthy();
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
    {
      number: 1,
      description: "Open Mail",
      purpose: "To find it",
      caution: null,
      deed: "open",
      theirs: false,
    },
    {
      number: 2,
      description: "Click the button “Send”",
      purpose: "To reply",
      caution,
      deed: "click",
      theirs: false,
    },
  ] satisfies Step[];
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

test("the options say that Sky-Dev only sees one app", async () => {
  const { answer } = core();
  render(<Panel />);
  await box();
  press("Options");
  expect(screen.queryByText(/Private mode/)).toBeNull();
  // The user chooses it in the settings, and comes back.
  answer.onlyApp = { id: "winword.exe", name: "Word" };
  fireEvent.focus(window);
  expect(await screen.findByText("Private mode: Sky-Dev only sees Word.")).toBeTruthy();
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
  await show({
    ...WORKING,
    question: { id: 7, text: "Which Anna?", permission: null, theirs: null, budget: null },
  });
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

test("answers a question where the cursor is", async () => {
  const { calls } = core();
  render(<Panel />);
  await box();
  const question = { id: 7, text: "Which Ana?", permission: null, theirs: null, budget: null };
  await show({ ...WORKING, question });
  expect(screen.getByText("Needs you")).toBeTruthy();
  type("Your answer", "Ana Ruiz");
  press("Send");
  // The core knows which question is open.
  expect(calls).toContainEqual(["tell_task", { text: "Ana Ruiz" }]);
  press("Skip");
  expect(calls).toContainEqual(["answer", { id: 7, button: "no" }]);
});

test("there is nowhere to type a password", async () => {
  const { calls, called } = core();
  render(<Panel />);
  const line = await box();
  await show(WORKING);
  type("Change the task", "hunter");
  const text = "Please enter your password.";
  await show({
    ...WORKING,
    question: { id: 5, text, permission: null, theirs: "surely", budget: null },
  });
  expect(screen.getByText(text)).toBeTruthy();
  expect(line).toHaveProperty("disabled", true);
  expect(screen.getAllByRole("textbox")).toHaveLength(1);
  expect(screen.queryByText("It is no password or code")).toBeNull();
  // Also not by way of what was typed before.
  fireEvent.submit(line);
  expect(called("tell_task")).toBe(false);
  press("I have done it");
  expect(calls).toContainEqual(["answer", { id: 5, button: "done" }]);
  press("Skip");
  expect(calls).toContainEqual(["answer", { id: 5, button: "no" }]);

  // It may only be a question about one.
  const about = "Should Chrome save the password for this site?";
  await show({
    ...WORKING,
    question: { id: 6, text: about, permission: null, theirs: "perhaps", budget: null },
  });
  expect(line).toHaveProperty("disabled", true);
  press("Yes");
  expect(calls).toContainEqual(["answer", { id: 6, button: "yes" }]);
  press("No");
  expect(calls).toContainEqual(["answer", { id: 6, button: "no" }]);
  press("I have done it");
  expect(calls).toContainEqual(["answer", { id: 6, button: "done" }]);
  // Then they can answer in words, which the core decides.
  press("It is no password or code");
  expect(calls).toContainEqual(["answer", { id: 6, button: "noSecret" }]);
});

test("words that did not get through can be sent again", async () => {
  const ended = "That task has already ended.";
  core(
    {},
    {
      tell_task: () => {
        // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the core does
        throw ended;
      },
    },
  );
  render(<Panel />);
  const line = await box();
  await show(WORKING);
  type("Change the task", "Send it to Bob, and not to Ana");
  press("Send");
  expect(await screen.findByText(ended)).toBeTruthy();
  expect(line).toHaveProperty("value", "Send it to Bob, and not to Ana");
});

test("asks about a single step that was said, while no task runs", async () => {
  const { calls } = core();
  render(<Panel />);
  await box();
  await hear({ state: "listening" });
  expect(screen.getByText("Listening")).toBeTruthy();
  const permission = { reason: "this may close something", seconds: 30, onlyShows: false };
  await show({
    ...IDLE,
    question: { id: 9, text: "Press alt+f4 in Notepad", permission, theirs: null, budget: null },
  });
  expect(screen.getByText("Needs you")).toBeTruthy();
  expect(screen.queryByText("Listening")).toBeNull();
  expect(screen.getByRole("alertdialog").textContent).toContain("Press alt+f4 in Notepad");
  // There is no task to pause or stop, only a question to answer.
  expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
  press("Allow once");
  expect(calls).toContainEqual(["answer", { id: 9, button: "yes" }]);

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
  const permission = { reason: "this may cost money", seconds: 30, onlyShows: false };
  await show({
    ...WORKING,
    question: { id: 8, text: "Click “Buy now”", permission, theirs: null, budget: null },
  });
  expect(screen.getByRole("alertdialog").textContent).toContain("because this may cost money");
  // The card must not take the keyboard: Enter would then answer it.
  expect(document.activeElement).toBe(line);
  await act(() => vi.advanceTimersByTimeAsync(5000));
  expect(screen.getByText("No answer in 25 seconds means no.")).toBeTruthy();
  // The phone rings, and they press Pause.
  const question = { id: 8, text: "Click “Buy now”", permission, theirs: null, budget: null };
  await show({ ...WORKING, phase: "paused", question });
  await act(() => vi.advanceTimersByTimeAsync(60_000));
  expect(screen.getByText(/The question waits/)).toBeTruthy();
  await show({ ...WORKING, question });
  expect(screen.getByText("No answer in 25 seconds means no.")).toBeTruthy();

  press("Do not allow");
  expect(calls).toContainEqual(["answer", { id: 8, button: "no" }]);
  press("Allow once");
  expect(calls).toContainEqual(["answer", { id: 8, button: "yes" }]);
});

test("asks whether a task goes on when the money for today is used up", async () => {
  const { calls, called } = core();
  render(<Panel />);
  const line = await box();
  const text = "Your budget for today is used up. Go on?";
  const budget = { limit: "$2.00", spent: "$2.03" };
  await show({ ...WORKING, question: { id: 11, text, permission: null, theirs: null, budget } });
  expect(screen.getByText("Needs you")).toBeTruthy();
  const card = within(screen.getByRole("alertdialog", { name: text }));
  expect(
    card.getByText("Today you have spent $2.03 of $2.00. The task waits for you."),
  ).toBeTruthy();
  expect(card.getAllByRole("button")).toHaveLength(2);
  // Silence is no answer here, so no time runs out.
  expect(screen.queryByText(/No answer in/)).toBeNull();
  press("Stop here");
  expect(calls).toContainEqual(["answer", { id: 11, button: "no" }]);
  press("Go on");
  expect(calls).toContainEqual(["answer", { id: 11, button: "yes" }]);

  // It is no question for words, so what is typed still changes the task.
  expect(screen.queryByLabelText("Your answer")).toBeNull();
  expect(line).toBe(screen.getByLabelText("Change the task"));
  type("Change the task", "Only the first one");
  expect(called("pause_task")).toBe(true);
  press("Send");
  expect(calls).toContainEqual(["tell_task", { text: "Only the first one" }]);
});

test("typing into the bar makes Sky-Dev wait where it uses the computer", async () => {
  const { calls, called } = core();
  render(<Panel />);
  const line = await box();
  const typed = async (task: Task, text: string) => {
    calls.length = 0;
    await show(task);
    fireEvent.change(line, { target: { value: text } });
    const waits = called("pause_task");
    fireEvent.change(line, { target: { value: "" } });
    return waits;
  };
  expect(await typed(WORKING, "Not")).toBe(true);
  expect(await typed({ ...WORKING, mode: "background" }, "Not")).toBe(true);
  // It does so already, or does nothing that the user could notice.
  expect(await typed({ ...WORKING, phase: "paused" }, "Not")).toBe(false);
  expect(await typed({ ...WORKING, mode: "guide" }, "Not")).toBe(false);
  expect(await typed(IDLE, "Not")).toBe(false);
  // Sky-Dev waits for exactly this.
  const which = { id: 4, text: "Which Anna?", permission: null, theirs: null, budget: null };
  expect(await typed({ ...WORKING, question: which }, "From work")).toBe(false);
  // Silence means no, but whoever is typing is not silent.
  const permission = { reason: "this may run a command", seconds: 30, onlyShows: true };
  const shows = { id: 5, text: "Open Terminal", permission, theirs: null, budget: null };
  expect(await typed({ ...WORKING, mode: "guide", question: shows }, "No, the")).toBe(true);

  // A click into the line is how it begins.
  calls.length = 0;
  await show(WORKING);
  fireEvent.pointerDown(line);
  expect(called("pause_task")).toBe(true);
});

const SEND: Step = {
  number: 2,
  description: "Click the button “Send”",
  purpose: "Schicke die Nachricht ab.",
  caution: null,
  deed: "click",
  theirs: false,
};
const GUIDING: Task = {
  ...IDLE,
  mode: "guide",
  phase: "yourTurn",
  request: "How do I reply to Ana?",
  steps: [{ ...SEND, number: 1, description: "Open Mail", deed: "open" }, SEND],
  marks: true,
};
/** The keyboard goes to the app that the user works in, or comes back. */
const leave = () => fireEvent.blur(window);
const comeBack = () => fireEvent.focus(window);

test("a guide says whose turn it is, and goes on when the user has done the step", async () => {
  const { calls, called } = core({ mode: "guide" });
  render(<Panel />);
  const line = await box();
  comeBack();
  fireEvent.change(line, { target: { value: "How do I reply to Ana?" } });
  // Coming back, the bar looks at the settings for a moment.
  await vi.waitFor(() => {
    expect(screen.getByRole("button", { name: "Play" })).toHaveProperty("disabled", false);
  });
  press("Play");
  expect(calls).toContainEqual(["start_task", { text: "How do I reply to Ana?", mode: "guide" }]);

  // The button is there from the beginning, so that nothing moves later.
  await show({ ...GUIDING, phase: "working", steps: [], marks: false });
  expect(screen.getByRole("button", { name: "I did it" })).toHaveProperty("disabled", true);
  expect(screen.queryByRole("button", { name: "Clear marks" })).toBeNull();
  await show(GUIDING);
  expect(screen.getByText("Your turn")).toBeTruthy();
  // What the model says comes first, and what Sky-Dev marked is there as well.
  expect(screen.getByText("Schicke die Nachricht ab.")).toBeTruthy();
  expect(screen.getByText("Click the button “Send”")).toBeTruthy();
  press("I did it");
  expect(called("did_it")).toBe(true);

  for (const [name, command] of [
    ["Show again", "show_again"],
    ["I need help", "need_help"],
    ["Clear marks", "clear_marks"],
    ["Do it for me", "do_it_for_me"],
  ] as const) {
    await act(async () => {
      press(name);
      await Promise.resolve();
    });
    expect(called(command), name).toBe(true);
  }
  type("Ask about this step", "Which one?");
  press("Send");
  expect(calls).toContainEqual(["tell_task", { text: "Which one?" }]);

  await show({ ...GUIDING, phase: "paused" });
  expect(screen.getByRole("button", { name: "I did it" })).toHaveProperty("disabled", true);
  press("Play");
  expect(called("continue_task")).toBe(true);
});

test("a password is not typed into the bar at its own step", async () => {
  core({ mode: "guide" });
  render(<Panel />);
  await box();
  const password = { ...SEND, deed: "type", theirs: true } as const;
  await show({ ...GUIDING, steps: [password] });
  const line = screen.getByLabelText("Type it in the app");
  expect(line).toHaveProperty("disabled", true);
  await show({ ...GUIDING, steps: [password], phase: "paused" });
  expect(line).toHaveProperty("disabled", true);
  // Sky-Dev plans the next step already.
  await show({ ...GUIDING, steps: [password], phase: "working" });
  expect(line).toHaveProperty("disabled", false);
});

test("a guide that waits for the user to come back can go on where they are", async () => {
  const { called } = core({ mode: "guide" });
  render(<Panel />);
  await box();
  leave();
  await show({ ...GUIDING, phase: "working", away: true, activity: "You are in another app." });
  expect(screen.getByText("Waiting")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "I did it" })).toBeNull();
  press("Go on here");
  expect(called("did_it")).toBe(true);
  comeBack();
  expect(screen.getByText("You are in another app.")).toBeTruthy();
});

test("what was explained just before a step stands with it", async () => {
  core({ mode: "guide" });
  render(<Panel />);
  await box();
  const explains = (purpose: string, caution: string | null = null): Step => ({
    ...SEND,
    description: `Note: ${purpose}`,
    purpose,
    caution,
    deed: null,
  });
  const steps = [
    explains("From before."),
    { ...SEND, description: "Open Mail" },
    explains("Up here.", "Careful: this may do harm."),
    SEND,
  ];
  await show({ ...GUIDING, steps });
  expect(screen.getByText("Up here.")).toBeTruthy();
  expect(screen.getByText("Careful: this may do harm.")).toBeTruthy();
  expect(screen.queryByText("From before.")).toBeNull();
  const said =
    "Careful: this may do harm. Up here. Schicke die Nachricht ab. Click the button “Send”";
  expect(screen.getByText(said).getAttribute("role")).toBe("status");
  // In the list, an explanation has its words once.
  press("Show steps (4)");
  expect(screen.queryByText("Note: Up here.")).toBeNull();
  expect(screen.getAllByText("Up here.")).toHaveLength(2);
});

test("the bar is one line while the user works in their app", async () => {
  core({ mode: "guide" });
  render(<Panel />);
  await box();
  await show(GUIDING);
  leave();
  expect(screen.queryByRole("region", { name: "Task" })).toBeNull();
  expect(screen.getByText("Your turn")).toBeTruthy();
  // Someone who hears the screen gets the whole step all the same.
  const said = "Schicke die Nachricht ab. Click the button “Send”";
  expect(screen.getByText(said).getAttribute("role")).toBe("status");
  // A warning and a question are never hidden.
  await show({ ...GUIDING, warning: "Sky-Dev cannot notice your clicks." });
  expect(screen.getByRole("alert").textContent).toContain("cannot notice");
  const permission = {
    reason: "this may run a command on your computer",
    seconds: 30,
    onlyShows: true,
  };
  await show({
    ...GUIDING,
    question: { id: 3, text: "Open Terminal", permission, theirs: null, budget: null },
  });
  expect(screen.getByRole("alertdialog").textContent).toContain("trying to trick you");
  expect(screen.getByRole("button", { name: "Show me" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Do not show it" })).toBeTruthy();

  await show(GUIDING);
  comeBack();
  expect(screen.getByRole("region", { name: "Task" })).toBeTruthy();
  // In every other mode the cards stay.
  leave();
  await show({ ...WORKING, steps: [SEND] });
  expect(screen.getByRole("region", { name: "Task" })).toBeTruthy();
});

test("what a finished task has left can be put away for good, or tried again", async () => {
  const { calls, called } = core();
  render(<Panel />);
  await box();
  const result = { worked: true, text: "It fetches new mail." };
  const answered: Task = { ...GUIDING, phase: "ended", steps: [], result };
  await show(answered);
  expect(screen.getByText("It fetches new mail.")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  press("Clear");
  expect(called("clear_marks")).toBe(true);
  // The core tells that the marks are gone. The answer does not come back.
  await show({ ...answered, marks: false });
  expect(screen.queryByText("It fetches new mail.")).toBeNull();

  // The next task is shown again. Trying again means everything that was said.
  await show(GUIDING);
  const wish = "How do I reply to Ana?\nThen: Not Ana, Bob";
  await show({ ...answered, wish, result: { worked: false, text: "Stopped." } });
  expect(screen.getByText("Stopped.")).toBeTruthy();
  press("Try again");
  await vi.waitFor(() => {
    expect(calls).toContainEqual(["start_task", { text: wish, mode: "control" }]);
  });
});

test("at the bottom of a display, the cards are above the pill", async () => {
  core();
  render(<Panel />);
  await box();
  const cards = () => screen.getByRole("heading", { level: 1 }).parentElement?.className;
  await show(WORKING);
  expect(cards()).not.toContain("flex-col-reverse");
  await show({ ...WORKING, below: true });
  expect(cards()).toContain("flex-col-reverse");
});

/** The line that offers version 1.2.3, if it is there. */
const offer = () => screen.queryByRole("region", { name: "Update" });

test("offers a newer version in one line, and leaves the keyboard to the pill", async () => {
  core({ update: "1.2.3" });
  render(<Panel />);
  const line = await box();
  await vi.waitFor(() => {
    expect(document.activeElement).toBe(line);
  });
  const notice = within(screen.getByRole("region", { name: "Update" }));
  expect(notice.getByText("Sky-Dev 1.2.3 is ready.")).toBeTruthy();
  expect(notice.getAllByRole("button").map(({ textContent }) => textContent)).toEqual([
    "Update",
    "Later",
  ]);
  // Someone who hears the screen is told about it, and keeps the line as well.
  expect(offer()?.closest("[role=status]")).toBeTruthy();
});

test("offers an update only while nothing runs and no other card is there", async () => {
  const { answer } = core({ update: "1.2.3" });
  render(<Panel />);
  await box();
  expect(offer()).toBeTruthy();

  const question = { id: 2, text: "Which Ana?", permission: null, theirs: null, budget: null };
  for (const task of [WORKING, { ...WORKING, phase: "paused" }, { ...IDLE, question }] as Task[]) {
    await show(task);
    expect(offer()).toBeNull();
    await show(IDLE);
    expect(offer()).toBeTruthy();
  }
  // What a task has left stays until the user puts it away.
  const result = { worked: true, text: "The mail to Ana is sent." };
  await show({ ...IDLE, phase: "ended", request: "Reply to Ana", result });
  expect(offer()).toBeNull();
  press("Clear");
  expect(offer()).toBeTruthy();

  await hear({ state: "listening", heard: "Open", note: "Say a little more." });
  expect(offer()).toBeNull();
  await hear({ problem: { text: "Sky-Dev found no microphone.", help: "retry" } });
  expect(offer()).toBeNull();
  await hear({});
  expect(offer()).toBeTruthy();
  press("Options");
  expect(offer()).toBeNull();
  press("Options");
  expect(offer()).toBeTruthy();

  // The user changes something in the settings, and comes back.
  answer.allowed = false;
  fireEvent.focus(window);
  await screen.findByRole("button", { name: "Allow" });
  expect(offer()).toBeNull();
  Object.assign(answer, { allowed: true, missing: "Choose a Planner model first." });
  fireEvent.focus(window);
  await screen.findByText("Choose a Planner model first.");
  expect(offer()).toBeNull();
});

test("a message about something that did not work comes before an update", async () => {
  const refusal = "Sky-Dev could not start. Try again.";
  core(
    { update: "1.2.3" },
    {
      start_task: () => {
        // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the core does
        throw refusal;
      },
    },
  );
  render(<Panel />);
  await box();
  type("What should Sky-Dev do?", "Reply to Ana");
  press("Play");
  expect(await screen.findByText(refusal)).toBeTruthy();
  expect(offer()).toBeNull();
});

test("what a Mac still has to allow comes before an update", async () => {
  const permissions: DoctorStatus["permissions"] = [
    { permission: "accessibility", access: "denied", required: true },
  ];
  const { answer } = core(
    { update: "1.2.3" },
    { doctor_status: () => ({ permissions, blockedWindows: [] }) },
  );
  render(<Panel />);
  await screen.findByRole("button", { name: "Allow Accessibility" });
  // The style sheet hides it then, and the test environment has none.
  const place = () => offer()?.closest(".peer-not-empty\\:hidden");
  expect(place()?.matches(".peer:not(:empty) ~ *")).toBe(true);

  cleanup();
  core({ ...answer });
  render(<Panel />);
  await box();
  expect(place()?.matches(".peer:empty ~ *")).toBe(true);
});

test("an update can wait until another day", async () => {
  const { answer, called } = core(
    { update: "1.2.3" },
    {
      put_off_update: () => {
        answer.update = null;
      },
    },
  );
  render(<Panel />);
  const line = await box();
  screen.getByRole("button", { name: "Later" }).focus();
  press("Later");
  expect(called("put_off_update")).toBe(true);
  // The button goes away, so the keyboard is in the pill again.
  expect(document.activeElement).toBe(line);
  await vi.waitFor(() => {
    expect(offer()).toBeNull();
  });
  expect(called("install_update")).toBe(false);

  // The next day the core offers it again.
  answer.update = "1.2.3";
  fireEvent.focus(window);
  expect(await screen.findByText("Sky-Dev 1.2.3 is ready.")).toBeTruthy();
});

test("offers an update beside everything else if the user has asked for it", async () => {
  const { answer } = core({ update: "1.2.3", missing: "Choose a Planner model first." });
  render(<Panel />);
  await box();
  expect(offer()).toBeNull();
  // They choose it in the menu of the icon.
  await act(() => emit("update-asked"));
  expect(await screen.findByText("Sky-Dev 1.2.3 is ready.")).toBeTruthy();
  const result = { worked: true, text: "The mail to Ana is sent." };
  await show({ ...IDLE, phase: "ended", request: "Reply to Ana", result });
  expect(offer()).toBeTruthy();
  expect(screen.getByText(result.text)).toBeTruthy();

  // From then on it waits for its turn again.
  answer.update = null;
  press("Later");
  await vi.waitFor(() => {
    expect(offer()).toBeNull();
  });
  answer.update = "1.2.4";
  answer.missing = null;
  fireEvent.focus(window);
  await vi.waitFor(() => {
    expect(screen.queryByText("Choose a Planner model first.")).toBeNull();
  });
  expect(offer()).toBeNull();
  press("Clear");
  expect(screen.getByText("Sky-Dev 1.2.4 is ready.")).toBeTruthy();
});

test("does not offer an update again that was no good", async () => {
  const refusal = "The signature of the update is wrong, so it was not installed.";
  const { answer } = core(
    { update: "1.2.3" },
    {
      install_update: () => {
        answer.update = null;
        // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the core does
        throw refusal;
      },
      update_status: () => ({ state: "none", checked: 1_798_300_000, refused: true }),
    },
  );
  render(<Panel />);
  const line = await box();
  press("Update");
  expect(await screen.findByText(refusal)).toBeTruthy();
  expect(screen.queryByText("Sky-Dev 1.2.3 is ready.")).toBeNull();
  expect(screen.queryByRole("button", { name: "Update" })).toBeNull();
  press("OK");
  expect(offer()).toBeNull();
  expect(document.activeElement).toBe(line);
});

test("updates from the bar, and shows in the same line how far it is", async () => {
  let update: Update = { state: "downloading", version: "1.2.3", percent: null };
  const { calls, called } = core(
    { update: "1.2.3" },
    // It does not return if it works, because the app is closed.
    { install_update: () => new Promise(() => undefined), update_status: () => update },
  );
  const asked = () => calls.filter(([name]) => name === "update_status").length;
  render(<Panel />);
  const line = await box();
  vi.useFakeTimers();
  await act(() => vi.advanceTimersByTimeAsync(5000));
  // As long as it is only offered, there is nothing to ask.
  expect(asked()).toBe(0);

  screen.getByRole("button", { name: "Update" }).focus();
  press("Update");
  expect(called("install_update")).toBe(true);
  expect(document.activeElement).toBe(line);
  expect(screen.queryByRole("button", { name: "Update" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Later" })).toBeNull();
  const progress = screen.getByRole("progressbar", { name: "Downloading Sky-Dev 1.2.3…" });
  expect(offer()?.contains(progress)).toBe(true);
  // Nobody knows yet how much there is.
  expect(progress.hasAttribute("value")).toBe(false);

  update = { state: "downloading", version: "1.2.3", percent: 42 };
  await act(() => vi.advanceTimersByTimeAsync(1000));
  expect(asked()).toBe(1);
  expect(progress).toHaveProperty("value", 42);
  expect(screen.getByText("42%")).toBeTruthy();
  update = { state: "installing", version: "1.2.3" };
  await act(() => vi.advanceTimersByTimeAsync(1000));
  expect(screen.getByText("Sky-Dev closes now and opens again by itself.")).toBeTruthy();
  expect(screen.queryByRole("progressbar")).toBeNull();
});

test("says why an update did not work, and offers it again", async () => {
  const refusal = "Sky-Dev could not reach GitHub. Check your internet connection, then try again.";
  const update: Update = { state: "ready", version: "1.2.3", notes: "" };
  core(
    { update: "1.2.3" },
    {
      install_update: () => {
        // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the core does
        throw refusal;
      },
      update_status: () => update,
    },
  );
  render(<Panel />);
  await box();
  press("Update");
  const message = await screen.findByText(refusal);
  expect(offer()?.contains(message)).toBe(true);
  expect(screen.getByText("Sky-Dev 1.2.3 is ready.")).toBeTruthy();
  await vi.waitFor(() => {
    expect(screen.getByRole("button", { name: "Update" })).toHaveProperty("disabled", false);
  });
  expect(screen.getByRole("button", { name: "Later" })).toBeTruthy();
});

test("still says what came of an update when a task was there meanwhile", async () => {
  const refusal =
    "A task has started in the meantime. The update is downloaded: press the button again when the task has ended.";
  let refuse: (message: string) => void = () => undefined;
  let update: Update = { state: "downloading", version: "1.2.3", percent: 90 };
  core(
    { update: "1.2.3" },
    {
      install_update: () =>
        new Promise((_, reject) => {
          refuse = reject;
        }),
      update_status: () => update,
    },
  );
  render(<Panel />);
  await box();
  press("Update");
  // They say something while it is downloaded.
  await show(WORKING);
  expect(offer()).toBeNull();
  update = { state: "ready", version: "1.2.3", notes: "" };
  await act(async () => {
    refuse(refusal);
    await new Promise((done) => setTimeout(done));
  });
  expect(screen.queryByText(refusal)).toBeNull();

  await show(IDLE);
  expect(screen.getByText(refusal)).toBeTruthy();
  expect(screen.getByRole("button", { name: "Update" })).toHaveProperty("disabled", false);
});

const NOTHING_DRAWN: Drawing = {
  pointer: null,
  marks: [],
  caption: null,
  captionOnTop: false,
  beside: null,
  avoid: [],
};
const HIGHLIGHT: Mark = {
  id: 1,
  shape: "highlight",
  area: { x: 100, y: 200, width: 80, height: 20 },
  from: null,
  note: {
    number: 1,
    deed: "doubleClick",
    text: "Öffne den Brief.",
    exact: "Double-click the list item “Letter”",
    caution: "Careful: this may send or publish something.",
  },
};

test("the overlay shows what to do, and clears it again", async () => {
  const { called } = core();
  render(<Overlay />);
  await vi.waitFor(() => {
    expect(called("overlay_painted")).toBe(true);
  });
  const draw = (drawing: Partial<Drawing>) =>
    act(() => emit("drawing", { ...NOTHING_DRAWN, ...drawing }));
  await draw({ marks: [HIGHLIGHT] });
  // The words of the model, then what Sky-Dev itself says, and the warning.
  const note = screen.getByText("Öffne den Brief.").closest("div")?.textContent;
  expect(note).toBe(
    "1Öffne den Brief.2×Double-click the list item “Letter”Careful: this may send or publish something.",
  );
  const shapes = () => document.querySelectorAll("main > div:empty, main > svg").length;
  expect(shapes()).toBe(1);
  // Each of the other shapes is drawn as a line, and words alone are not.
  for (const [shape, count] of [
    ["circle", 1],
    ["arrow", 1],
    ["note", 0],
  ] as const) {
    await draw({ marks: [{ ...HIGHLIGHT, shape, note: null }] });
    expect(shapes(), shape).toBe(count);
  }
  await draw({});
  expect(screen.queryByText("Öffne den Brief.")).toBeNull();

  // A warning may stand alone, at something that was only pointed out.
  const caution = "Careful: this may switch it off.";
  const bare = { number: null, deed: null, text: null, exact: null, caution };
  await draw({ marks: [{ ...HIGHLIGHT, note: bare }] });
  expect(screen.getByText(caution).parentElement?.children).toHaveLength(1);

  // Without words of a model, Sky-Dev's own are all there is.
  const exact = "Click the button “Send”";
  await draw({
    pointer: { x: 5, y: 6 },
    caption: { number: null, deed: null, text: null, exact, caution: null },
  });
  expect(screen.getAllByText(exact)).toHaveLength(1);
});

test("the caption stands under the bar when the bottom is needed", async () => {
  core();
  render(<Overlay />);
  const caption = { number: 1, deed: "open", text: "Open it", exact: null, caution: null } as const;
  const place = () => screen.getByText("Open it").closest<HTMLElement>(".absolute")?.style.top;
  const avoid = [{ x: 300, y: 24, width: 644, height: 84 }];
  await act(() => emit("drawing", { ...NOTHING_DRAWN, caption, avoid }));
  expect(place()).toBe(`${(window.innerHeight - 144).toString()}px`);
  await act(() => emit("drawing", { ...NOTHING_DRAWN, caption, captionOnTop: true, avoid }));
  expect(place()).toBe("120px");
  // The Start menu lies over everything, so the words are beside it.
  const beside = { x: 100, y: 200, width: 400, height: 300 };
  await act(() => emit("drawing", { ...NOTHING_DRAWN, caption, beside, avoid }));
  expect(place()).toBe("510px");
});

test("the small button takes the drawings off the screen", () => {
  const { called } = core();
  render(<ClearMarks />);
  press("Clear marks");
  expect(called("clear_marks")).toBe(true);
});
