import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";

import type { Mark, PanelStatus, Task } from "./ipc";
import { Overlay } from "./Overlay";
import { Panel } from "./Panel";

const IDLE: Task = {
  mode: "preview",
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

/** Stands in for the core, and returns the commands that were called. */
function core(status: Partial<PanelStatus> = {}, commands: Record<string, () => unknown> = {}) {
  const calls: [string, unknown][] = [];
  const answer: PanelStatus = {
    task: IDLE,
    missing: null,
    consentFor: [],
    controlAllowed: false,
    mode: "preview",
    ...status,
  };
  mockWindows("panel");
  mockIPC(
    (command, args) => {
      calls.push([command, args]);
      if (command === "panel_status") return structuredClone(answer);
      return commands[command]?.() ?? null;
    },
    { shouldMockEvents: true },
  );
  return { answer, calls };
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
const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));

afterEach(async () => {
  vi.useRealTimers();
  cleanup();
  // The pages stop listening a moment after they are gone.
  await new Promise((done) => setTimeout(done));
  clearMocks();
});

test("points to the settings while no model is chosen", async () => {
  const { calls } = core({ missing: "Choose a Planner model first." });
  render(<Panel />);
  expect(await screen.findByText("Choose a Planner model first.")).toBeTruthy();
  expect(screen.queryByRole("textbox")).toBeNull();
  press("Open Settings");
  expect(calls.map(([command]) => command)).toContain("open_settings");
});

test("takes no task before the user agrees to what is sent", async () => {
  const { answer } = core(
    { consentFor: ["Anthropic", "OpenAI"] },
    {
      agree: () => {
        answer.consentFor = [];
      },
    },
  );
  render(<Panel />);
  expect(await screen.findByText("Anthropic and OpenAI")).toBeTruthy();
  expect(screen.queryByRole("textbox")).toBeNull();
  press("I agree");
  expect(await screen.findByLabelText("What should Sky-Dev do?")).toBeTruthy();
});

test("starts a task with Enter, and changes it while it runs", async () => {
  const { calls } = core();
  render(<Panel />);
  const box = await screen.findByLabelText("What should Sky-Dev do?");
  fireEvent.change(box, { target: { value: "Reply to Ana" } });
  fireEvent.keyDown(box, { key: "Enter", shiftKey: true });
  expect(calls.some(([command]) => command === "start_task")).toBe(false);
  await act(async () => {
    fireEvent.keyDown(box, { key: "Enter" });
    await Promise.resolve();
  });
  expect(calls).toContainEqual(["start_task", { text: "Reply to Ana", mode: "preview" }]);

  await show(WORKING);
  fireEvent.change(screen.getByLabelText("Change the task"), { target: { value: "Shorter" } });
  press("Send");
  expect(calls).toContainEqual(["tell_task", { text: "Shorter" }]);

  press("Pause");
  expect(calls.map(([command]) => command)).toContain("pause_task");
  await show({ ...WORKING, phase: "paused" });
  expect(screen.getByText("Paused. Press Play to go on.")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Pause" })).toBeNull();
  press("Play");
  expect(calls.map(([command]) => command)).toContain("continue_task");
  press("Stop");
  expect(calls.map(([command]) => command)).toContain("stop_task");
});

test("shows the steps, their dangers and the result", async () => {
  core();
  render(<Panel />);
  await screen.findByRole("textbox");
  const caution = "Sky-Dev would ask you first, because this may send or publish something.";
  await show({
    ...WORKING,
    steps: [
      { number: 1, description: "Open Mail", purpose: "To find it", caution: null },
      { number: 2, description: "Click the button “Send”", purpose: "To reply", caution },
    ],
  });
  expect(screen.getAllByRole("listitem")).toHaveLength(2);
  expect(screen.getByText(caution)).toBeTruthy();

  press("Hide steps");
  expect(screen.queryByRole("listitem")).toBeNull();
  expect(screen.getByText("Click the button “Send”")).toBeTruthy();

  await show({ ...WORKING, phase: "paused", continuesAlone: true });
  expect(screen.getByText("Paused while you use the computer.")).toBeTruthy();

  await show({ ...IDLE, phase: "ended", result: { worked: false, text: "Stopped." } });
  expect(screen.getByText("Stopped.")).toBeTruthy();
  expect(screen.getByText("This was a preview. Nothing was changed.")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
});

test("Control has to be switched on, and is not mistaken for a preview", async () => {
  const { answer, calls } = core();
  render(<Panel />);
  const control = await screen.findByRole("radio", { name: "Control" });
  expect(control).toHaveProperty("disabled", true);
  press("Turn on Control");
  expect(calls.map(([command]) => command)).toContain("open_settings");

  // The user comes back from the settings.
  answer.controlAllowed = true;
  answer.mode = "control";
  fireEvent.focus(window);
  await vi.waitFor(() => {
    expect(control).toHaveProperty("checked", true);
  });
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "Sort my files" } });
  press("Play");
  expect(calls).toContainEqual(["start_task", { text: "Sort my files", mode: "control" }]);

  const result = { worked: true, text: "Sorted." };
  await show({ ...IDLE, mode: "control", phase: "ended", result });
  expect(screen.getByText("Sorted.")).toBeTruthy();
  expect(screen.queryByText(/Nothing was changed/)).toBeNull();
});

test("answers a question", async () => {
  const { calls } = core();
  render(<Panel />);
  await screen.findByRole("textbox");
  await show({ ...WORKING, question: { id: 7, text: "Which Ana?", permission: null } });
  fireEvent.change(screen.getByLabelText("Your answer"), { target: { value: "Ana Ruiz" } });
  press("Answer");
  expect(calls).toContainEqual(["answer", { id: 7, text: "Ana Ruiz" }]);
  press("Skip");
  expect(calls).toContainEqual(["answer", { id: 7, text: null }]);
});

test("asks for permission with a time limit, and nothing is allowed by accident", async () => {
  const { calls } = core();
  render(<Panel />);
  await screen.findByRole("textbox");
  vi.useFakeTimers();
  const permission = { reason: "this may cost money", seconds: 30 };
  await show({ ...WORKING, question: { id: 8, text: "Click “Buy now”", permission } });
  expect(screen.getByRole("alertdialog").textContent).toContain("because this may cost money");
  // The card must not take the keyboard while the user is typing.
  expect(document.activeElement).toBe(document.body);
  await act(() => vi.advanceTimersByTimeAsync(5000));
  expect(screen.getByText("No answer in 25 seconds means no.")).toBeTruthy();

  press("Do not allow");
  expect(calls).toContainEqual(["answer", { id: 8, text: null }]);
  press("Allow once");
  expect(calls).toContainEqual(["answer", { id: 8, text: "yes" }]);
});

test("the overlay marks a place, and clears it again", async () => {
  const { calls } = core();
  render(<Overlay />);
  await vi.waitFor(() => {
    expect(calls.map(([command]) => command)).toContain("overlay_painted");
  });
  const outline = { x: 10, y: 20, width: 30, height: 40 };
  const mark: Mark = { x: 25, y: 40, outline, text: "Click the button “Send”" };
  await act(() => emit("mark", mark));
  expect(screen.getByText("Click the button “Send”").parentElement?.style.left).toBe("25px");
  await act(() => emit("mark", null));
  expect(screen.queryByText("Click the button “Send”")).toBeNull();
});
