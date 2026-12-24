import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";

import type { DoctorStatus, Report } from "./ipc";
import { SettingsWindow } from "./SettingsWindow";

const INFO = { name: "Sky-Dev", version: "1.2.3", os: "windows", arch: "x86_64" };
const STATUS: DoctorStatus = {
  permissions: [
    { permission: "accessibility", access: "granted", required: true },
    { permission: "microphone", access: "denied", required: false },
  ],
  blockedWindows: ["Registry Editor"],
};

/** Answers each command, and returns the commands that were called. */
function answer(answers: Record<string, unknown>) {
  const calls: [string, unknown][] = [];
  mockIPC((command, payload) => {
    calls.push([command, payload]);
    if (command === "preferences") return { controlAllowed: false, mode: "preview" };
    if (!(command in answers)) throw new Error(`${command} is not answered`);
    return answers[command];
  });
  return calls;
}

const openDoctor = () => {
  render(<SettingsWindow />);
  fireEvent.click(screen.getByRole("button", { name: "Doctor" }));
};

afterEach(() => {
  cleanup();
  clearMocks();
  vi.useRealTimers();
});

test("shows the version and system reported by the core", async () => {
  answer({ app_info: INFO });
  render(<SettingsWindow />);
  expect(await screen.findByText("1.2.3")).toBeTruthy();
  expect(screen.getByText("Windows (x86_64)")).toBeTruthy();
});

test("says what to do when the core does not answer", async () => {
  answer({});
  render(<SettingsWindow />);
  expect((await screen.findByRole("alert")).textContent).toContain("open it again");
});

test("switches Control mode on", async () => {
  const calls = answer({ app_info: INFO, allow_control: null });
  render(<SettingsWindow />);
  const box = await screen.findByRole("checkbox", { name: /mouse and keyboard/ });
  await vi.waitFor(() => {
    expect(box).toHaveProperty("disabled", false);
  });
  expect(box).toHaveProperty("checked", false);
  fireEvent.click(box);
  await vi.waitFor(() => {
    expect(box).toHaveProperty("checked", true);
  });
  expect(calls).toContainEqual(["allow_control", { allowed: true }]);
});

test("lists permissions and asks for a missing one", async () => {
  const calls = answer({ app_info: INFO, doctor_status: STATUS, request_permission: null });
  openDoctor();
  fireEvent.click(await screen.findByRole("button", { name: "Allow Microphone" }));
  expect(calls).toContainEqual(["request_permission", { permission: "microphone" }]);
  expect(screen.queryByRole("button", { name: "Allow Accessibility" })).toBeNull();
  expect(screen.getByText("Registry Editor")).toBeTruthy();
});

test("notices a permission that was granted elsewhere", async () => {
  vi.useFakeTimers();
  const answers: Record<string, unknown> = { app_info: INFO, doctor_status: STATUS };
  answer(answers);
  openDoctor();
  await act(() => vi.advanceTimersByTimeAsync(0));
  expect(screen.getByRole("button", { name: "Allow Microphone" })).toBeTruthy();

  answers.doctor_status = {
    permissions: [{ permission: "microphone", access: "granted", required: false }],
    blockedWindows: [],
  } satisfies DoctorStatus;
  await act(() => vi.advanceTimersByTimeAsync(2000));
  expect(screen.queryByRole("button", { name: "Allow Microphone" })).toBeNull();
});

test("runs a check and shows what failed", async () => {
  const report: Report = {
    passed: false,
    summary: "Try again.",
    items: [
      { label: "Click", detail: "Noticed after 5 ms", passed: true },
      { label: "Scroll", detail: "No reaction", passed: false },
    ],
    pictures: [],
  };
  answer({ app_info: INFO, doctor_status: STATUS, check_controls: report });
  openDoctor();
  const section = within(screen.getByRole("region", { name: "Use the mouse and keyboard" }));
  fireEvent.click(section.getByRole("button", { name: /^Test / }));

  // Other checks would fight over the mouse.
  for (const button of screen.getAllByRole("button", { name: /^Test/ })) {
    expect(button).toHaveProperty("disabled", true);
  }
  expect(await section.findByText("Failed.")).toBeTruthy();
  expect(section.getAllByRole("listitem")[1]?.textContent).toContain("Failed: Scroll");
});

test("tests the shortcut that was chosen", async () => {
  const report: Report = { passed: true, summary: "Good.", items: [], pictures: [] };
  const calls = answer({ app_info: INFO, doctor_status: STATUS, check_shortcut: report });
  openDoctor();
  const section = within(screen.getByRole("region", { name: "Talk shortcut" }));
  fireEvent.change(section.getByRole("combobox"), { target: { value: "Ctrl+Alt+Space" } });
  fireEvent.click(section.getByRole("button", { name: /^Test / }));
  expect(await section.findByText("Passed.")).toBeTruthy();
  expect(calls).toContainEqual(["check_shortcut", { shortcut: "Ctrl+Alt+Space" }]);
});
