import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";

import type { DoctorStatus, Preferences, Report, VoiceStatus } from "./ipc";
import { SettingsWindow } from "./SettingsWindow";

const INFO = { name: "Sky-Dev", version: "1.2.3", os: "windows", arch: "x86_64" };
const STATUS: DoctorStatus = {
  permissions: [
    { permission: "accessibility", access: "granted", required: true },
    { permission: "microphone", access: "denied", required: false },
  ],
  blockedWindows: ["Registry Editor"],
};

/** What the core has saved. */
let preferences: Preferences;
let voice: VoiceStatus;

/**
 * Answers each command, and returns the commands that were called. An answer
 * that is a function is called, so that it can refuse as the core does.
 */
function answer(answers: Record<string, unknown>) {
  preferences = { allowed: false, hears: false, mode: "preview", caution: "dangerous" };
  voice = {
    shortcut: "Ctrl+Space",
    shortcutName: "Ctrl+Space",
    keysByLabel: true,
    onOpen: true,
    whileWorking: true,
    speaks: true,
    shortcutProblem: null,
  };
  const calls: [string, unknown][] = [];
  mockIPC((command, payload) => {
    calls.push([command, payload]);
    if (command === "preferences") return { ...preferences };
    if (command === "voice_status") return { ...voice };
    if (!(command in answers)) throw new Error(`${command} is not answered`);
    const given = answers[command];
    const result: unknown = typeof given === "function" ? (given as () => unknown)() : given;
    // What the core saves when it does not refuse.
    if (["allow_control", "set_caution"].includes(command)) Object.assign(preferences, payload);
    if (command === "allow_microphone")
      preferences.hears = (payload as { allowed: boolean }).allowed;
    if (command === "set_voice_options") Object.assign(voice, payload);
    if (command === "set_talk_shortcut") {
      const { shortcut } = payload as { shortcut: string };
      Object.assign(voice, { shortcut, shortcutName: shortcut });
    }
    return result;
  });
  return calls;
}

const named = (calls: [string, unknown][]) => calls.map(([name]) => name);

/** Opens General and starts to wait for the keys of a new talk shortcut. */
async function changeShortcut() {
  const change = await screen.findByRole("button", { name: "Change the talk shortcut" });
  await vi.waitFor(() => {
    expect(change).toHaveProperty("disabled", false);
  });
  fireEvent.click(change);
  return screen.findByLabelText("New talk shortcut");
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

test("gives and takes back the one permission, and chooses when to be asked", async () => {
  const calls = answer({ app_info: INFO, allow_control: null, set_caution: null });
  render(<SettingsWindow />);
  const box = await screen.findByRole("checkbox", { name: /see my screen and use my mouse/ });
  await vi.waitFor(() => {
    expect(box).toHaveProperty("disabled", false);
  });
  expect(box).toHaveProperty("checked", false);
  fireEvent.click(box);
  await vi.waitFor(() => {
    expect(box).toHaveProperty("checked", true);
  });
  expect(calls).toContainEqual(["allow_control", { allowed: true }]);

  // Asking only before dangerous steps is how it starts out.
  const usual = screen.getByRole("radio", { name: /Before dangerous steps/ });
  expect(usual).toHaveProperty("checked", true);
  const never = screen.getByRole("radio", { name: /^Never/ });
  expect(screen.getByText(/cost you money or files/)).toBeTruthy();
  fireEvent.click(never);
  await vi.waitFor(() => {
    expect(never).toHaveProperty("checked", true);
  });
  expect(calls).toContainEqual(["set_caution", { caution: "never" }]);
});

test("shows a permission that was given in the pill", async () => {
  answer({ app_info: INFO });
  render(<SettingsWindow />);
  const box = await screen.findByRole("checkbox", { name: /see my screen and use my mouse/ });
  await vi.waitFor(() => {
    expect(box).toHaveProperty("disabled", false);
  });
  preferences.allowed = true;
  fireEvent.focus(window);
  await vi.waitFor(() => {
    expect(box).toHaveProperty("checked", true);
  });
});

test("lets Sky-Dev listen only once it may work at all", async () => {
  const calls = answer({ app_info: INFO, allow_control: null, allow_microphone: null });
  render(<SettingsWindow />);
  const work = await screen.findByRole("checkbox", { name: /see my screen and use my mouse/ });
  const listen = screen.getByRole("checkbox", { name: /listen through my microphone/ });
  await vi.waitFor(() => {
    expect(work).toHaveProperty("disabled", false);
  });
  expect(listen).toHaveProperty("disabled", true);

  fireEvent.click(work);
  await vi.waitFor(() => {
    expect(listen).toHaveProperty("disabled", false);
  });
  expect(listen).toHaveProperty("checked", false);
  fireEvent.click(listen);
  await vi.waitFor(() => {
    expect(listen).toHaveProperty("checked", true);
  });
  expect(calls).toContainEqual(["allow_microphone", { allowed: true }]);
});

test("chooses when Sky-Dev listens", async () => {
  const calls = answer({ app_info: INFO, set_voice_options: null });
  render(<SettingsWindow />);
  const onOpen = await screen.findByRole("checkbox", { name: "Listen as soon as the bar opens" });
  const working = screen.getByRole("checkbox", { name: /while Sky-Dev works/ });
  const speaks = screen.getByRole("checkbox", { name: /^Say answers aloud/ });
  await vi.waitFor(() => {
    expect(onOpen).toHaveProperty("checked", true);
  });
  expect(speaks).toHaveProperty("checked", true);
  fireEvent.click(onOpen);
  await vi.waitFor(() => {
    expect(onOpen).toHaveProperty("checked", false);
  });
  expect(calls).toContainEqual([
    "set_voice_options",
    { onOpen: false, whileWorking: true, speaks: true },
  ]);
  fireEvent.click(working);
  await vi.waitFor(() => {
    expect(working).toHaveProperty("checked", false);
  });
  expect(calls).toContainEqual([
    "set_voice_options",
    { onOpen: false, whileWorking: false, speaks: true },
  ]);
  // Whoever turns the voice off is told where it speaks from and who hears it.
  expect(screen.getByText(/People near you can hear it/)).toBeTruthy();
  fireEvent.click(speaks);
  await vi.waitFor(() => {
    expect(speaks).toHaveProperty("checked", false);
  });
  expect(calls).toContainEqual([
    "set_voice_options",
    { onOpen: false, whileWorking: false, speaks: false },
  ]);
});

test("reads a new talk shortcut by what is printed on the key", async () => {
  const calls = answer({ app_info: INFO, hold_talk_shortcut: null, set_talk_shortcut: null });
  render(<SettingsWindow />);
  const field = await changeShortcut();
  // The old keys must not start listening while the new ones are pressed.
  expect(calls).toContainEqual(["hold_talk_shortcut", { held: true }]);
  await vi.waitFor(() => {
    expect(document.activeElement).toBe(field);
  });

  // Ctrl alone is not a shortcut yet.
  fireEvent.keyDown(field, { key: "Control", code: "ControlLeft", keyCode: 17, ctrlKey: true });
  expect(named(calls)).not.toContain("set_talk_shortcut");
  // On a German keyboard, the key in the place of Y is the Z.
  fireEvent.keyDown(field, { key: "z", code: "KeyY", keyCode: 90, ctrlKey: true, altKey: true });
  expect(await screen.findByText("Ctrl+Alt+Z")).toBeTruthy();
  expect(calls).toContainEqual(["set_talk_shortcut", { shortcut: "Ctrl+Alt+Z" }]);
  expect(await screen.findByText(/Hold these keys while you speak/)).toBeTruthy();
  // The core takes its keys back only after the change, or it would take the old ones.
  const order = named(calls);
  expect(order.lastIndexOf("hold_talk_shortcut")).toBeGreaterThan(
    order.indexOf("set_talk_shortcut"),
  );
  expect(calls).toContainEqual(["hold_talk_shortcut", { held: false }]);
});

test("on a Mac, reads a new talk shortcut by where the key is", async () => {
  const calls = answer({ app_info: INFO, hold_talk_shortcut: null, set_talk_shortcut: null });
  voice.keysByLabel = false;
  render(<SettingsWindow />);
  const field = await changeShortcut();
  // Option changes what a key types, and a German keyboard what is printed on it.
  fireEvent.keyDown(field, { key: "Ω", code: "KeyY", keyCode: 90, altKey: true, metaKey: true });
  await vi.waitFor(() => {
    expect(calls).toContainEqual(["set_talk_shortcut", { shortcut: "Alt+Super+Y" }]);
  });
  // Keys the core has its own names for.
  fireEvent.keyDown(await changeShortcut(), {
    key: "F8",
    code: "F8",
    keyCode: 119,
    shiftKey: true,
  });
  await vi.waitFor(() => {
    expect(calls).toContainEqual(["set_talk_shortcut", { shortcut: "Shift+F8" }]);
  });
});

test("keeps the old talk shortcut when the new keys cannot be used", async () => {
  const refusal = "Most apps use these keys to copy, paste, undo, save or select everything.";
  const calls = answer({
    app_info: INFO,
    hold_talk_shortcut: null,
    set_talk_shortcut: () => {
      // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the core does
      throw refusal;
    },
  });
  const released = () =>
    calls.filter(
      ([name, payload]) => name === "hold_talk_shortcut" && !(payload as { held: boolean }).held,
    );
  render(<SettingsWindow />);
  fireEvent.keyDown(await changeShortcut(), { key: "c", code: "KeyC", keyCode: 67, ctrlKey: true });
  expect(await screen.findByText(refusal)).toBeTruthy();
  expect(screen.getByText("Ctrl+Space")).toBeTruthy();
  expect(released()).toHaveLength(1);

  // Esc gives up, and so does leaving the field. The core is not asked.
  fireEvent.keyDown(await changeShortcut(), { key: "Escape", code: "Escape", keyCode: 27 });
  await vi.waitFor(() => {
    expect(released()).toHaveLength(2);
  });
  fireEvent.blur(await changeShortcut());
  await vi.waitFor(() => {
    expect(released()).toHaveLength(3);
  });
  expect(named(calls).filter((name) => name === "set_talk_shortcut")).toHaveLength(1);
  expect(screen.queryByLabelText("New talk shortcut")).toBeNull();
});

test("shows why the talk shortcut does not work", async () => {
  answer({ app_info: INFO });
  voice.shortcutProblem = "Another app or the system already uses Ctrl+Space.";
  render(<SettingsWindow />);
  expect((await screen.findByRole("alert")).textContent).toContain("already uses Ctrl+Space");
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

test("tests the talk shortcut that is saved", async () => {
  const report: Report = { passed: true, summary: "Good.", items: [], pictures: [] };
  const calls = answer({ app_info: INFO, doctor_status: STATUS, check_shortcut: report });
  Object.assign(voice, { shortcut: "Ctrl+Alt+KeyJ", shortcutName: "Ctrl+Alt+J" });
  openDoctor();
  const section = within(screen.getByRole("region", { name: "Talk shortcut" }));
  expect(await section.findByText(/hold Ctrl\+Alt\+J for a moment/)).toBeTruthy();
  fireEvent.click(section.getByRole("button", { name: /^Test / }));
  expect(await section.findByText("Passed.")).toBeTruthy();
  expect(calls).toContainEqual(["check_shortcut", { shortcut: "Ctrl+Alt+KeyJ" }]);
});

test("says a sentence aloud", async () => {
  const report: Report = {
    passed: true,
    summary: "Sky-Dev said a sentence with your system's voice.",
    items: [{ label: "Voice", detail: "One sentence in 4.3 seconds", passed: true }],
    pictures: [],
  };
  const calls = answer({ app_info: INFO, doctor_status: STATUS, check_speech: report });
  openDoctor();
  const section = within(screen.getByRole("region", { name: "Speak aloud" }));
  expect(section.getByText(/Nothing is sent anywhere/)).toBeTruthy();
  fireEvent.click(section.getByRole("button", { name: /^Test / }));
  expect(await section.findByText(/One sentence in 4.3 seconds/)).toBeTruthy();
  expect(named(calls)).toContain("check_speech");
});

test("listens to the microphone for a moment", async () => {
  const report: Report = {
    passed: true,
    summary: "Sky-Dev can hear this microphone. Nothing was recorded or sent.",
    items: [
      { label: "Microphone", detail: "Headset", passed: true },
      { label: "Sound", detail: "Loudest: 62%", passed: true },
    ],
    pictures: [],
  };
  const calls = answer({ app_info: INFO, doctor_status: STATUS, check_microphone: report });
  openDoctor();
  const section = within(screen.getByRole("region", { name: "Hear the microphone" }));
  expect(section.getByText(/Nothing is recorded or sent/)).toBeTruthy();
  fireEvent.click(section.getByRole("button", { name: /^Test / }));
  expect(await section.findByText(/Loudest: 62%/)).toBeTruthy();
  expect(named(calls)).toContain("check_microphone");
});
