import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";

import type {
  Choices,
  DoctorStatus,
  KnownApp,
  PastTask,
  Preferences,
  Report,
  Totals,
  Update,
  UsageSummary,
  VoiceStatus,
} from "./ipc";
import { SettingsWindow } from "./SettingsWindow";

// This page has tests of its own.
vi.mock("./Licences", () => ({
  Licences: ({ onBack }: { onBack: () => void }) => (
    <>
      <h1>The licences</h1>
      <button type="button" onClick={onBack}>
        Back
      </button>
    </>
  ),
}));

const INFO = { name: "Sky-Dev", version: "1.2.3", os: "windows", arch: "x86_64" };
const STATUS: DoctorStatus = {
  permissions: [
    { permission: "accessibility", access: "granted", required: true },
    { permission: "microphone", access: "denied", required: false },
  ],
  blockedWindows: ["Registry Editor"],
};

const CHOICES: Choices = {
  language: "english",
  instructions: "",
  followsInstructions: true,
  pace: "normal",
  mostSteps: 40,
  mostMinutes: 10,
  pictureSize: 1280,
  hiddenApps: [],
  onlyApp: null,
  lastOnlyApp: null,
  keepsHistory: true,
  learns: true,
  keepsPictures: false,
  budgetCents: null,
  looksForUpdates: true,
  appNotes: [],
  historyDays: null,
  appearance: "system",
  place: "middle",
  showsBird: true,
  keepsCard: false,
  speechSpeed: "normal",
  microphone: null,
};

/** What the core has saved. */
let preferences: Preferences;
let voice: VoiceStatus;
let startsAtLogin: boolean;
/** What it knows about a newer version. */
let update: Update;

/**
 * Answers each command, and returns the commands that were called. An answer
 * that is a function is called, so that it can refuse as the core does.
 */
function answer(answers: Record<string, unknown>) {
  preferences = {
    allowed: false,
    hears: false,
    mode: "control",
    caution: "essentials",
    asks: { send: false, delete: false, close: false, shell: false },
    ...structuredClone(CHOICES),
  };
  startsAtLogin = false;
  update = { state: "none", checked: null, refused: false };
  voice = {
    shortcut: "Ctrl+Space",
    shortcutName: "Ctrl+Space",
    keysByLabel: true,
    shortcutProblem: null,
    name: "Hey Jarvis",
    shortName: "Jarvis",
    call: "Hey Jarvis",
    nameProblem: null,
    hearsName: false,
    ear: "normal",
    whileWorking: true,
    speaks: true,
    talksOver: false,
    showsAsleep: true,
    hasKey: false,
    knowsMe: false,
    onlyMe: false,
    voice: null,
    hearing: { by: "this computer", problem: null },
  };
  const calls: [string, unknown][] = [];
  mockIPC(
    (command, payload) => {
      calls.push([command, payload]);
      if (command === "preferences") return { ...preferences };
      if (command === "voice_status") return { ...voice };
      if (command === "starts_at_login") return startsAtLogin;
      if (command === "is_welcomed" && !(command in answers)) return true;
      if (command === "microphones") return ["Headset", "Webcam"];
      if (command === "update_status" && !(command in answers)) return { ...update };
      if (command === "save_choices" && !(command in answers)) {
        const { choices } = payload as { choices: Choices };
        Object.assign(preferences, choices);
        return { ...choices };
      }
      if (!(command in answers)) throw new Error(`${command} is not answered`);
      const given = answers[command];
      const result: unknown = typeof given === "function" ? (given as () => unknown)() : given;
      // What the core saves when it does not refuse.
      if (["allow_control", "set_asks", "set_caution", "set_mode"].includes(command))
        Object.assign(preferences, payload);
      if (command === "allow_microphone")
        preferences.hears = (payload as { allowed: boolean }).allowed;
      if (command === "set_starts_at_login")
        startsAtLogin = (payload as { starts: boolean }).starts;
      if (command === "set_voice_options") Object.assign(voice, payload);
      if (command === "set_talk_shortcut") {
        const { shortcut } = payload as { shortcut: string };
        Object.assign(voice, { shortcut, shortcutName: shortcut });
      }
      return result;
    },
    { shouldMockEvents: true },
  );
  return calls;
}

const named = (calls: [string, unknown][]) => calls.map(([name]) => name);

const openPage = (name: string) => {
  render(<SettingsWindow />);
  fireEvent.click(screen.getByRole("button", { name }));
};
const openDoctor = () => {
  openPage("Doctor");
};
const card = async (name: string) => within(await screen.findByRole("region", { name }));
/** Every change is sent together with everything else that is saved. */
const saved = (calls: [string, unknown][]) =>
  calls
    .filter(([name]) => name === "save_choices")
    .map(([, payload]) => (payload as { choices: Choices }).choices);
/** Waits until it can be used, which is when the core has said what is saved. */
const ready = (control: HTMLElement) =>
  vi.waitFor(() => {
    expect(control).toHaveProperty("disabled", false);
  });

afterEach(async () => {
  vi.useRealTimers();
  cleanup();
  // The page stops listening a moment after it is gone.
  await new Promise((done) => setTimeout(done));
  clearMocks();
});

test("shows the version and system reported by the core", async () => {
  answer({ app_info: INFO });
  openPage("About");
  expect(await screen.findByText("1.2.3")).toBeTruthy();
  expect(screen.getByText("Windows (x86_64)")).toBeTruthy();
});

test("says what to do when the core does not answer", async () => {
  answer({});
  openPage("About");
  expect((await screen.findByRole("alert")).textContent).toContain("open it again");
});

test("gives and takes back the one permission, and chooses when to be asked", async () => {
  const calls = answer({ app_info: INFO, allow_control: null, set_caution: null });
  openPage("Modes & safety");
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

  // Asking only about essentials is how it starts out.
  const usual = screen.getByRole("radio", { name: /Only essentials/ });
  expect(usual).toHaveProperty("checked", true);
  const never = screen.getByRole("radio", { name: /^Never/ });
  expect(screen.getByText(/reach other people/).textContent).toContain(
    "anybody who can speak to Sky-Dev can have it do everything",
  );
  fireEvent.click(never);
  await vi.waitFor(() => {
    expect(never).toHaveProperty("checked", true);
  });
  expect(calls).toContainEqual(["set_caution", { caution: "never" }]);
});

test("shows a permission that was given in the card of the agent", async () => {
  answer({ app_info: INFO });
  openPage("Modes & safety");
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
  openPage("Modes & safety");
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

test("chooses what Sky-Dev does with a task, and the permission changes nothing about that", async () => {
  const calls = answer({ app_info: INFO, set_mode: null, allow_control: null });
  openPage("Modes & safety");
  const control = await screen.findByRole("radio", { name: "Control" });
  await vi.waitFor(() => {
    expect(control).toHaveProperty("checked", true);
  });
  expect(screen.getByText(/Clicks and types by itself/)).toBeTruthy();
  const guide = screen.getByRole("radio", { name: "Guide" });
  fireEvent.click(guide);
  await vi.waitFor(() => {
    expect(guide).toHaveProperty("checked", true);
  });
  expect(calls).toContainEqual(["set_mode", { mode: "guide" }]);

  const box = screen.getByRole("checkbox", { name: /see my screen and use my mouse/ });
  fireEvent.click(box);
  await vi.waitFor(() => {
    expect(box).toHaveProperty("checked", true);
  });
  expect(guide).toHaveProperty("checked", true);
  expect(preferences.mode).toBe("guide");
});

test("another window can open a page, and one that is not there changes nothing", async () => {
  answer({ app_info: INFO });
  render(<SettingsWindow />);
  await screen.findByRole("heading", { name: "General" });
  await act(() => emit("settings-page", "Voice"));
  expect(await screen.findByRole("heading", { name: "Voice" })).toBeTruthy();
  await act(() => emit("settings-page", "Nothing"));
  expect(screen.getByRole("heading", { name: "Voice" })).toBeTruthy();
});

test("says that listening may also mean waiting for its name", async () => {
  answer({ app_info: INFO });
  openPage("Modes & safety");
  // Saving the first name is enough for that.
  const name = /Once you have given it a name, it also listens for that name all the time/;
  expect(await screen.findByText(name)).toBeTruthy();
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

test("has a page for each part of the settings", () => {
  answer({ app_info: INFO });
  render(<SettingsWindow />);
  const pages = within(screen.getByRole("navigation", { name: "Settings" }));
  expect(pages.getAllByRole("button").map(({ textContent }) => textContent)).toEqual([
    "General",
    "Providers & models",
    "Modes & safety",
    "Voice",
    "Name & voice",
    "Privacy",
    "Instructions",
    "Memory",
    "Usage",
    "History",
    "Doctor",
    "About",
  ]);
});

test("starts with the computer if the user wants that", async () => {
  const calls = answer({ app_info: INFO, set_starts_at_login: null });
  render(<SettingsWindow />);
  const box = await screen.findByRole("checkbox", { name: /^Start Sky-Dev when I sign in/ });
  await ready(box);
  expect(box).toHaveProperty("checked", false);
  fireEvent.click(box);
  await vi.waitFor(() => {
    expect(box).toHaveProperty("checked", true);
  });
  expect(calls).toContainEqual(["set_starts_at_login", { starts: true }]);

  // Someone turned it off in the settings of the system.
  startsAtLogin = false;
  fireEvent.focus(window);
  await vi.waitFor(() => {
    expect(box).toHaveProperty("checked", false);
  });
});

test("changes the pace, and leaves everything else as it is", async () => {
  const calls = answer({ app_info: INFO });
  openPage("Modes & safety");
  const working = await card("How Sky-Dev works");
  const fast = working.getByRole("radio", { name: "Fast" });
  await ready(fast);
  expect(working.getByRole("radio", { name: "Normal" })).toHaveProperty("checked", true);
  expect(working.getByText(/Good for most tasks/)).toBeTruthy();
  fireEvent.click(fast);
  await vi.waitFor(() => {
    expect(fast).toHaveProperty("checked", true);
  });
  // And nothing of the preferences that have a command of their own.
  expect(saved(calls)).toEqual([{ ...CHOICES, pace: "fast" }]);
});

test("says why something could not be saved, and shows what is saved", async () => {
  const refusal = "Sky-Dev could not save this. Free some space on your disk, then try again.";
  answer({
    app_info: INFO,
    save_choices: () => {
      // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the core does
      throw refusal;
    },
  });
  openPage("Modes & safety");
  const working = await card("How Sky-Dev works");
  const steps = working.getByRole("spinbutton", { name: "steps" });
  await ready(steps);
  fireEvent.click(working.getByRole("radio", { name: "Careful" }));
  expect(await working.findByText(refusal)).toBeTruthy();
  expect(working.getByRole("radio", { name: "Normal" })).toHaveProperty("checked", true);

  // What was typed is still there, to be tried again.
  fireEvent.change(steps, { target: { value: "90" } });
  fireEvent.blur(steps);
  await vi.waitFor(() => {
    expect(working.getAllByText(refusal)).toHaveLength(2);
  });
  expect(steps).toHaveProperty("value", "90");
});

test("keeps the instructions of the user, and never loses what they are typing", async () => {
  const calls = answer({ app_info: INFO });
  preferences.instructions = "Be brief.";
  openPage("Instructions");
  const working = await card("Your instructions");
  const text = working.getByRole("textbox", { name: "Your instructions" });
  const save = working.getByRole("button", { name: "Save the instructions" });
  await vi.waitFor(() => {
    expect(text).toHaveProperty("value", "Be brief.");
  });
  expect(working.getByText(/do not write a password here/)).toBeTruthy();
  expect(save).toHaveProperty("disabled", true);

  fireEvent.change(text, { target: { value: "Write in British English." } });
  expect(save).toHaveProperty("disabled", false);
  // They look something up in another window, and come back. The page has loaded
  // again when it shows what has changed there.
  preferences.pace = "careful";
  fireEvent.focus(window);
  await act(() => new Promise((done) => setTimeout(done)));
  expect(text).toHaveProperty("value", "Write in British English.");

  fireEvent.click(save);
  expect(await screen.findByText("Saved.")).toBeTruthy();
  expect(saved(calls)).toEqual([
    { ...CHOICES, pace: "careful", instructions: "Write in British English." },
  ]);
  expect(save).toHaveProperty("disabled", true);

  // It says how much is used, and what is typed now is not saved.
  expect(working.getByText("25 of 2,000 characters")).toBeTruthy();
  fireEvent.change(text, { target: { value: "x".repeat(1501) } });
  expect(working.getByText("1,501 of 2,000 characters")).toBeTruthy();
  expect(screen.queryByText("Saved.")).toBeNull();
  fireEvent.click(working.getByRole("button", { name: /^Undo what you have changed/ }));
  expect(text).toHaveProperty("value", "Write in British English.");

  // They can be left out for a while.
  fireEvent.click(working.getByRole("checkbox", { name: "Follow my instructions" }));
  await vi.waitFor(() => {
    expect(saved(calls).at(-1)).toMatchObject({ followsInstructions: false });
  });
});

test("limits how long a task may take, and shows what the core made of it", async () => {
  const calls = answer({ app_info: INFO });
  openPage("Modes & safety");
  const working = await card("How Sky-Dev works");
  const steps = working.getByRole("spinbutton", { name: "steps" });
  const minutes = working.getByRole("spinbutton", { name: "minutes" });
  await ready(steps);
  expect(steps).toHaveProperty("value", "40");
  expect(minutes).toHaveProperty("value", "10");

  // Leaving the field without a change, or without a number, saves nothing.
  fireEvent.blur(steps);
  fireEvent.change(steps, { target: { value: "" } });
  fireEvent.blur(steps);
  await vi.waitFor(() => {
    expect(steps).toHaveProperty("value", "40");
  });
  expect(saved(calls)).toEqual([]);

  fireEvent.change(minutes, { target: { value: "25" } });
  expect(saved(calls)).toEqual([]);
  fireEvent.keyDown(minutes, { key: "Enter" });
  expect(await screen.findByText("Saved.")).toBeTruthy();
  expect(saved(calls)).toEqual([{ ...CHOICES, mostMinutes: 25 }]);
  expect(minutes).toHaveProperty("value", "25");

  // Far too many, and fewer than none.
  for (const [typed, moved] of [
    ["900", 200],
    ["-3", 5],
  ] as const) {
    fireEvent.change(steps, { target: { value: typed } });
    fireEvent.blur(steps);
    await vi.waitFor(() => {
      expect(steps).toHaveProperty("value", moved.toString());
    });
    expect(saved(calls).at(-1)).toEqual({ ...CHOICES, mostMinutes: 25, mostSteps: moved });
  }
});

test("shows a number as the core has saved it", async () => {
  const calls = answer({
    app_info: INFO,
    save_choices: () => ({ ...CHOICES, mostSteps: 120 }),
  });
  openPage("Modes & safety");
  const working = await card("How Sky-Dev works");
  const steps = working.getByRole("spinbutton", { name: "steps" });
  await ready(steps);
  fireEvent.change(steps, { target: { value: "150" } });
  fireEvent.blur(steps);
  await vi.waitFor(() => {
    expect(steps).toHaveProperty("value", "120");
  });
  expect(saved(calls)).toEqual([{ ...CHOICES, mostSteps: 150 }]);
});

test("a number is saved when the window is left, and can be typed on afterwards", async () => {
  const calls = answer({ app_info: INFO });
  openPage("Modes & safety");
  const working = await card("How Sky-Dev works");
  const steps = working.getByRole("spinbutton", { name: "steps" });
  await ready(steps);
  act(() => {
    steps.focus();
  });
  fireEvent.change(steps, { target: { value: "15" } });
  // The field still has the keyboard, but the window does not.
  fireEvent.blur(steps);
  await vi.waitFor(() => {
    expect(saved(calls)).toEqual([{ ...CHOICES, mostSteps: 15 }]);
  });
  fireEvent.focus(window);
  await screen.findByText("Saved.");
  expect(steps).toHaveProperty("value", "15");
  fireEvent.change(steps, { target: { value: "150" } });
  act(() => {
    steps.blur();
  });
  await vi.waitFor(() => {
    expect(saved(calls).at(-1)).toEqual({ ...CHOICES, mostSteps: 150 });
  });
});

const WORD: KnownApp = { id: "winword.exe", name: "Word" };
const CHAT: KnownApp = { id: "whatsapp.exe", name: "WhatsApp" };
const names = (list: HTMLElement) =>
  within(list)
    .getAllByRole("option")
    .map(({ textContent }) => textContent);

test("sees only one app, once the user has said which", async () => {
  const calls = answer({ app_info: INFO, open_apps: [CHAT, WORD] });
  openPage("Privacy");
  const sight = await card("What Sky-Dev may see");
  const one = sight.getByRole("checkbox", { name: "Private mode" });
  const list = sight.getByRole("combobox", { name: "The app that Sky-Dev may see" });
  expect(one).toHaveProperty("checked", false);
  expect(sight.getByText(/everything else is black, and it is not told/)).toBeTruthy();
  expect(list).toHaveProperty("disabled", true);

  fireEvent.click(one);
  expect(list).toHaveProperty("disabled", false);
  await vi.waitFor(() => {
    expect(names(list)).toEqual(["Choose an app", "WhatsApp", "Word"]);
  });
  expect(sight.getByText("Nothing changes until you choose an app")).toBeTruthy();
  expect(saved(calls)).toEqual([]);

  fireEvent.change(list, { target: { value: WORD.id } });
  await vi.waitFor(() => {
    expect(list).toHaveProperty("value", WORD.id);
  });
  expect(saved(calls)).toEqual([{ ...CHOICES, onlyApp: WORD }]);
  expect(sight.queryByText(/Nothing changes/)).toBeNull();

  fireEvent.click(one);
  await vi.waitFor(() => {
    expect(one).toHaveProperty("checked", false);
  });
  expect(saved(calls).at(-1)).toEqual(CHOICES);
  expect(list).toHaveProperty("disabled", true);
});

test("takes the last app for the private mode again", async () => {
  const calls = answer({ app_info: INFO, open_apps: [CHAT] });
  Object.assign(preferences, { lastOnlyApp: WORD });
  openPage("Privacy");
  const sight = await card("What Sky-Dev may see");
  fireEvent.click(sight.getByRole("checkbox", { name: "Private mode" }));
  await vi.waitFor(() => {
    expect(saved(calls)).toEqual([{ ...CHOICES, onlyApp: WORD, lastOnlyApp: WORD }]);
  });
});

test("shows the one app also when it is not open", async () => {
  answer({ app_info: INFO, open_apps: [CHAT] });
  Object.assign(preferences, { onlyApp: WORD, hiddenApps: [CHAT] });
  openPage("Privacy");
  const sight = await card("What Sky-Dev may see");
  const list = sight.getByRole("combobox", { name: "The app that Sky-Dev may see" });
  await vi.waitFor(() => {
    expect(names(list)).toEqual(["Choose an app", "Word", "WhatsApp"]);
  });
  expect(list).toHaveProperty("value", WORD.id);

  // An app that is never seen is not seen here either.
  expect(sight.queryByText(/sees nothing at all/)).toBeNull();
  fireEvent.change(list, { target: { value: CHAT.id } });
  expect(await sight.findByText(/WhatsApp is also on the list below/)).toBeTruthy();
});

test("never sees the apps on the list of the user", async () => {
  const calls = answer({ app_info: INFO, open_apps: [CHAT, WORD] });
  openPage("Privacy");
  const never = await card("Always hidden apps");
  fireEvent.click(never.getByRole("button", { name: "Add an app" }));
  // These have no button that takes them away.
  expect(never.getByText("Password managers")).toBeTruthy();
  expect(never.queryByRole("button", { name: /^Remove/ })).toBeNull();

  // One that is open. Only the button adds it: with the keyboard, the list goes
  // through each of the apps before the right one.
  const list = never.getByRole("combobox", { name: "An app that is open" });
  await vi.waitFor(() => {
    expect(names(list)).toEqual(["Choose an app", "WhatsApp", "Word"]);
  });
  fireEvent.change(list, { target: { value: CHAT.id } });
  expect(saved(calls)).toEqual([]);
  fireEvent.click(never.getByRole("button", { name: "Add the app that you have chosen" }));
  expect(await screen.findByText("WhatsApp is on the list now.")).toBeTruthy();
  expect(saved(calls)).toEqual([{ ...CHOICES, hiddenApps: [CHAT] }]);
  expect(names(list)).toEqual(["Choose an app", "Word"]);
  expect(list).toHaveProperty("value", "");

  // One that is not open, by its name. Nobody can tell whether it is right.
  const field = never.getByRole("textbox", { name: "An app that is not open" });
  const add = never.getByRole("button", { name: "Add the app that you have typed" });
  expect(add).toHaveProperty("disabled", true);
  fireEvent.change(field, { target: { value: " My Bank " } });
  fireEvent.click(add);
  expect(
    await screen.findByText(/^My Bank is on the list now, but no app with this name is open\./),
  ).toBeTruthy();
  const bank = { id: "My Bank", name: "My Bank" };
  expect(saved(calls).at(-1)).toEqual({ ...CHOICES, hiddenApps: [CHAT, bank] });
  await vi.waitFor(() => {
    expect(field).toHaveProperty("value", "");
  });

  // The same one twice would only be confusing.
  fireEvent.change(field, { target: { value: "whatsapp" } });
  fireEvent.click(add);
  expect(await screen.findByText("whatsapp is already on the list.")).toBeTruthy();
  expect(saved(calls)).toHaveLength(2);

  fireEvent.click(never.getByRole("button", { name: "Remove WhatsApp" }));
  expect(await screen.findByText("WhatsApp is no longer on the list.")).toBeTruthy();
  expect(saved(calls).at(-1)).toEqual({ ...CHOICES, hiddenApps: [bank] });
  expect(never.queryByRole("button", { name: "Remove WhatsApp" })).toBeNull();
  expect(never.getByRole("button", { name: "Remove My Bank" })).toBeTruthy();
});

test("chooses how sharp the pictures are", async () => {
  const calls = answer({ app_info: INFO, open_apps: [] });
  openPage("Privacy");
  const pictures = await card("What Sky-Dev may see");
  const size = pictures.getByRole("combobox", { name: "Picture size" });
  expect(size).toHaveProperty("value", "1280");
  expect(names(size)).toHaveLength(4);
  fireEvent.change(size, { target: { value: "1920" } });
  await vi.waitFor(() => {
    expect(size).toHaveProperty("value", "1920");
  });
  expect(saved(calls)).toEqual([{ ...CHOICES, pictureSize: 1920 }]);
});

const COST: Totals = {
  requests: 3,
  inputTokens: 12_000,
  outputTokens: 300,
  nanodollars: 12_300_000,
  unpricedRequests: 0,
};
const REPLIED: PastTask = {
  id: 3,
  at: 1_798_300_000,
  request: "Reply to Ana",
  mode: "control",
  steps: ["Open Mail", "Click the button “Send”"],
  worked: true,
  outcome: "The mail to Ana is sent.",
  seconds: 42,
  cost: COST,
};
const PAST: PastTask[] = [
  REPLIED,
  { ...REPLIED, id: 2, request: "Pay the bill", mode: "guide", worked: false, outcome: "Stopped." },
  { ...REPLIED, id: 1, request: "Sort my files", steps: [], worked: null, outcome: "" },
  { ...REPLIED, id: 0, request: "What time is it?", mode: "talk", steps: [], outcome: "Ten." },
];

test("shows what was learned, and forgets it one by one or all at once", async () => {
  let known = [
    { id: 2, at: 1_766_700_000, isWay: true, text: "Bills are in the folder Office." },
    { id: 1, at: 1_766_600_000, isWay: false, text: "Their sister is called Anu." },
  ];
  const calls = answer({
    app_info: INFO,
    lessons: () => known,
    forget_lesson: () => {
      known = known.slice(1);
      return null;
    },
    forget_everything: () => {
      known = [];
      return null;
    },
  });
  openPage("Memory");
  const [bills, sister] = await screen.findAllByRole("listitem");
  expect(bills?.textContent).toContain("How it is done");
  expect(sister?.textContent).toContain("About you");
  fireEvent.click(screen.getByRole("button", { name: "Forget: Bills are in the folder Office." }));
  expect(await screen.findByText("Forgotten.")).toBeTruthy();
  expect(calls).toContainEqual(["forget_lesson", { id: 2 }]);
  expect(screen.getAllByRole("listitem")).toHaveLength(1);

  fireEvent.click(screen.getByRole("button", { name: "Forget everything" }));
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Keep" }));
  expect(named(calls)).not.toContain("forget_everything");
  fireEvent.click(screen.getByRole("button", { name: "Forget" }));
  expect(await screen.findByText(/^Nothing yet/)).toBeTruthy();

  fireEvent.click(screen.getByRole("checkbox", { name: "Learn from our talks and tasks" }));
  await vi.waitFor(() => {
    expect(saved(calls)).toEqual([{ ...CHOICES, learns: false }]);
  });
});

test("shows the tasks of before, with their steps", async () => {
  answer({ app_info: INFO, history: PAST });
  openPage("History");
  await screen.findByText("Reply to Ana");
  const [replied, paid, sorted, asked] = screen.getAllByRole("listitem");
  const when = new Date(REPLIED.at * 1000).toLocaleTimeString(undefined, { timeStyle: "short" });
  expect(replied?.textContent).toContain(`${when} · 2 steps · 0:42Control`);
  expect(replied?.textContent).toContain("Cost: $0.0123");
  expect(paid?.textContent).toContain("Guide");
  expect(paid?.textContent).toContain("stopped");
  expect(asked?.textContent).toContain("Talk");
  expect(sorted?.textContent).toContain("not finished");

  const toggle = screen.getByRole("button", { name: /^Reply to Ana/ });
  expect(toggle.getAttribute("aria-expanded")).toBe("false");
  expect(screen.queryByText("Open Mail")).toBeNull();
  fireEvent.click(toggle);
  expect(toggle.getAttribute("aria-expanded")).toBe("true");
  expect(replied?.textContent).toContain("✓ Finished – The mail to Ana is sent.");
  const steps = within(screen.getByRole("list", { name: "Steps" })).getAllByRole("listitem");
  expect(steps.map(({ textContent }) => textContent)).toEqual(REPLIED.steps);
  fireEvent.click(toggle);
  expect(screen.queryByText("Open Mail")).toBeNull();

  // Nobody knows how this one would have ended.
  if (!sorted) throw new Error("four tasks");
  fireEvent.click(within(sorted).getByRole("button"));
  expect(sorted.textContent).toContain("Sky-Dev was closed before it ended.");
});

test("says so when there are no tasks, and what is kept", async () => {
  const calls = answer({ app_info: INFO, history: [], open_pictures: null });
  openPage("History");
  expect(await screen.findByText("No tasks yet")).toBeTruthy();
  expect(screen.getByText(/only on this computer: what you asked, the steps/)).toBeTruthy();
  const tasks = screen.getByRole("checkbox", { name: "Keep a history of my tasks" });
  const pictures = screen.getByRole("checkbox", { name: /^Keep the pictures of each task/ });
  expect(tasks).toHaveProperty("checked", true);
  expect(pictures).toHaveProperty("checked", false);
  expect(screen.getByText(/They show what was on your screen/)).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Open the folder" })).toBeNull();

  // Two at once, and neither takes the other back.
  fireEvent.click(tasks);
  fireEvent.click(pictures);
  fireEvent.click(await screen.findByRole("button", { name: "Open the folder" }));
  expect(tasks).toHaveProperty("checked", false);
  expect(saved(calls)).toEqual([
    { ...CHOICES, keepsHistory: false },
    { ...CHOICES, keepsHistory: false, keepsPictures: true },
  ]);
  await vi.waitFor(() => {
    expect(named(calls)).toContain("open_pictures");
  });
  expect(screen.getByText(/Sky-Dev does not keep a history now/)).toBeTruthy();
});

test("deletes the history only after asking once more", async () => {
  let past = PAST;
  const calls = answer({
    app_info: INFO,
    history: () => past,
    wipe_history: () => {
      past = [];
      return null;
    },
  });
  openPage("History");
  await screen.findByText("Reply to Ana");
  const question = "Erase all of it? This cannot be undone.";
  const ask = () => fireEvent.click(screen.getByRole("button", { name: "Erase all history" }));
  ask();
  // Whoever presses Enter once too often keeps everything.
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Keep" }));
  expect(screen.getByRole("group", { name: question })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Keep" }));
  expect(screen.queryByText(question)).toBeNull();
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Erase all history" }));
  expect(named(calls)).not.toContain("wipe_history");

  ask();
  expect(named(calls)).not.toContain("wipe_history");
  fireEvent.click(screen.getByRole("button", { name: "Erase" }));
  expect(await screen.findByText("The history is gone.")).toBeTruthy();
  expect(named(calls).filter((name) => name === "wipe_history")).toHaveLength(1);
  expect(screen.queryByText("Reply to Ana")).toBeNull();
  expect(screen.getByText("No tasks yet")).toBeTruthy();
});

test("asks before more is spent than the user wants on a day", async () => {
  const usage: UsageSummary = {
    ...{ today: COST, week: COST, tasks: [], tasksThisWeek: 0, byProvider: [], days: [] },
    pricesFrom: "24 December 2026",
  };
  const calls = answer({ app_info: INFO, usage });
  openPage("Usage");
  const budget = await card("Daily budget");
  const box = budget.getByRole("checkbox", { name: "Ask me before I spend more than" });
  const amount = budget.getByRole("spinbutton", { name: "Dollars a day" });
  await ready(box);
  expect(box).toHaveProperty("checked", false);
  expect(amount).toHaveProperty("disabled", true);
  expect(budget.getByText(/Requests whose price is not known do not count/)).toBeTruthy();

  // What the field shows is what is saved.
  expect(amount).toHaveProperty("value", "5.00");
  fireEvent.click(box);
  await ready(amount);
  expect(saved(calls)).toEqual([{ ...CHOICES, budgetCents: 500 }]);

  for (const [typed, cents, shown] of [
    ["2.5", 250, "2.50"],
    ["0", 10, "0.10"],
    ["1.119", 112, "1.12"],
  ] as const) {
    fireEvent.change(amount, { target: { value: typed } });
    fireEvent.blur(amount);
    await vi.waitFor(() => {
      expect(amount).toHaveProperty("value", shown);
    });
    expect(saved(calls).at(-1)).toEqual({ ...CHOICES, budgetCents: cents });
  }
  expect(screen.getByText("Saved.")).toBeTruthy();

  // Without a limit, the amount stays there for another time.
  fireEvent.click(box);
  await vi.waitFor(() => {
    expect(box).toHaveProperty("checked", false);
  });
  expect(saved(calls).at(-1)).toEqual(CHOICES);
  expect(amount).toHaveProperty("value", "1.12");
});

const LOOKED_AT = 1_798_300_000;
const NOTES = "Faster than before.\n\n- Fewer mistakes\n- Quieter";
const READY: Update = { state: "ready", version: "1.2.4", notes: NOTES };
const openAbout = () => {
  openPage("About");
  return card("About Sky-Dev");
};
/** Shows what the core knows by now, as if the user came back to the window. */
const comeBack = async (newer: Update) => {
  update = newer;
  fireEvent.focus(window);
  await act(() => new Promise((done) => setTimeout(done)));
};

test("says that this is the newest version, and when it looked", async () => {
  answer({ app_info: INFO });
  const about = await openAbout();
  // It cannot know that before it has looked.
  expect(await about.findByText("Sky-Dev has not looked for a newer version yet.")).toBeTruthy();
  expect(about.queryByText(/Last looked/)).toBeNull();

  await comeBack({ state: "none", checked: LOOKED_AT, refused: false });
  expect(about.getByText("You have the newest version.")).toBeTruthy();
  const date = { dateStyle: "medium", timeStyle: "short" } as const;
  const when = new Date(LOOKED_AT * 1000).toLocaleString(undefined, date);
  expect(about.getByText(/Last looked/).textContent).toBe(`Last looked: ${when}`);

  // There was a newer one, and somebody has pressed Update on the card.
  await comeBack({ state: "none", checked: LOOKED_AT, refused: true });
  expect(about.queryByText("You have the newest version.")).toBeNull();
  expect(about.getByText(/refused a newer version, because its signature is wrong/)).toBeTruthy();
});

test("looks for a newer version, and says what is new in it", async () => {
  let finish = () => {};
  const calls = answer({
    app_info: INFO,
    check_for_update: () =>
      new Promise<Update>((done) => {
        finish = () => {
          update = READY;
          done(update);
        };
      }),
  });
  const about = await openAbout();
  fireEvent.click(await about.findByRole("button", { name: "Look for updates" }));
  // It says so at once, and there is nothing to press twice.
  expect(about.getByText("Looking for a newer version…").getAttribute("role")).toBe("status");
  expect(about.queryByRole("button", { name: "Look for updates" })).toBeNull();
  expect(named(calls)).toContain("check_for_update");
  // The button is gone, but the keyboard is still where it was.
  expect(document.activeElement).toBe(about.getByRole("group", { name: "Updates" }));

  finish();
  expect(await about.findByText("Sky-Dev 1.2.4 is ready.")).toBeTruthy();
  // As plain text with all its lines. It may be long, so the keyboard can scroll it.
  const notes = about.getByRole("region", { name: "What is new in Sky-Dev 1.2.4" });
  expect(notes.textContent).toBe(NOTES);
  expect(notes.className).toContain("whitespace-pre-wrap");
  expect(notes.tabIndex).toBe(0);
  const start = about.getByRole("button", { name: "Update and restart" });
  expect(document.getElementById(start.getAttribute("aria-describedby") ?? "")?.textContent).toBe(
    "Sky-Dev closes for a moment and opens again. Your settings, keys and history stay.",
  );

  // There may be nothing to say about it.
  await comeBack({ ...READY, notes: "" });
  expect(about.queryByRole("region", { name: /What is new/ })).toBeNull();
  expect(about.getByRole("button", { name: "Update and restart" })).toBeTruthy();
});

test("says why it could not look for a newer version, and can try again", async () => {
  const refusal = "Sky-Dev could not reach GitHub. Check your internet connection, then try again.";
  answer({
    app_info: INFO,
    check_for_update: () => {
      // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the core does
      throw refusal;
    },
  });
  const about = await openAbout();
  fireEvent.click(await about.findByRole("button", { name: "Look for updates" }));
  expect(await about.findByText(refusal)).toBeTruthy();
  await ready(about.getByRole("button", { name: "Look for updates" }));
  // Nobody knows now whether this is the newest one, also if it was the last time.
  await comeBack({ state: "none", checked: LOOKED_AT, refused: false });
  expect(about.queryByText("You have the newest version.")).toBeNull();
  expect(about.queryByText(/Last looked/)).toBeNull();

  // They look at their connection, and come back. It still says what was wrong.
  await comeBack(update);
  expect(about.getByText(refusal)).toBeTruthy();
});

test("updates, and shows how far it is until Sky-Dev closes", async () => {
  vi.useFakeTimers();
  // It does not return if it works, because the app is closed.
  const calls = answer({ app_info: INFO, install_update: () => new Promise(() => undefined) });
  update = READY;
  const asked = () => named(calls).filter((name) => name === "update_status").length;
  const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
  openPage("About");
  await wait(0);
  const about = within(screen.getByRole("region", { name: "About Sky-Dev" }));
  // While nothing is going on, it is not asked again and again.
  const before = asked();
  await wait(5000);
  expect(asked()).toBe(before);

  fireEvent.click(about.getByRole("button", { name: "Update and restart" }));
  expect(named(calls)).toContain("install_update");
  expect(about.queryByRole("button", { name: "Update and restart" })).toBeNull();
  const progress = about.getByRole("progressbar", { name: "Downloading Sky-Dev 1.2.4…" });
  // Nobody knows yet how much there is.
  expect(progress.hasAttribute("value")).toBe(false);
  expect(about.queryByText(/%/)).toBeNull();

  update = { state: "downloading", version: "1.2.4", percent: 42 };
  await wait(1000);
  expect(asked()).toBe(before + 1);
  expect(progress).toHaveProperty("value", 42);
  expect(progress).toHaveProperty("max", 100);
  expect(about.getByText("42%")).toBeTruthy();

  update = { state: "installing", version: "1.2.4" };
  await wait(1000);
  expect(about.getByText("Sky-Dev closes now and opens again by itself.")).toBeTruthy();
  expect(about.queryByRole("progressbar")).toBeNull();
});

test("says why an update did not work, and can try again", async () => {
  const refusal = "A task is running. Wait until it has ended, or stop it. Then update.";
  answer({
    app_info: INFO,
    install_update: () => {
      // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the core does
      throw refusal;
    },
  });
  update = READY;
  const about = await openAbout();
  fireEvent.click(await about.findByRole("button", { name: "Update and restart" }));
  expect(await about.findByText(refusal)).toBeTruthy();
  await ready(about.getByRole("button", { name: "Update and restart" }));
  expect(about.getByText("Sky-Dev 1.2.4 is ready.")).toBeTruthy();
});

test("follows what was begun elsewhere, and stops asking when it is over", async () => {
  vi.useFakeTimers();
  const calls = answer({ app_info: INFO });
  update = { state: "checking" };
  const asked = () => named(calls).filter((name) => name === "update_status").length;
  const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
  openPage("About");
  await wait(0);
  expect(screen.getByText("Looking for a newer version…")).toBeTruthy();
  update = { state: "none", checked: LOOKED_AT, refused: false };
  await wait(1000);
  expect(screen.getByText("You have the newest version.")).toBeTruthy();
  const before = asked();
  await wait(5000);
  expect(asked()).toBe(before);
});

test("a copy that cannot update itself says where new versions are", async () => {
  answer({ app_info: INFO });
  update = { state: "off" };
  const about = await openAbout();
  expect(await about.findByText(/This copy of Sky-Dev cannot update itself/)).toBeTruthy();
  expect(about.getByText(/from the place where you found this one/)).toBeTruthy();
  // It never asks, so there is nothing to choose either.
  expect(about.queryByRole("checkbox")).toBeNull();
  expect(about.getAllByRole("button").map(({ textContent }) => textContent)).toEqual(["Open"]);
});

test("stops looking for updates once a day, and nothing on the page takes that back", async () => {
  const calls = answer({ app_info: INFO });
  const about = await openAbout();
  const box = await about.findByRole("checkbox", { name: "Look for updates once a day" });
  await ready(box);
  expect(box).toHaveProperty("checked", true);
  expect(about.getByText(/That says nothing about you or your tasks/)).toBeTruthy();
  fireEvent.click(box);
  await vi.waitFor(() => {
    expect(box).toHaveProperty("checked", false);
  });
  expect(saved(calls)).toEqual([{ ...CHOICES, looksForUpdates: false }]);

  // Another page saves the same things.
  fireEvent.click(screen.getByRole("button", { name: "Modes & safety" }));
  const fast = (await card("How Sky-Dev works")).getByRole("radio", { name: "Fast" });
  await ready(fast);
  fireEvent.click(fast);
  await vi.waitFor(() => {
    expect(fast).toHaveProperty("checked", true);
  });
  expect(saved(calls).at(-1)).toEqual({ ...CHOICES, looksForUpdates: false, pace: "fast" });
});

test("says why the daily look could not be saved", async () => {
  const refusal = "Sky-Dev could not save this. Free some space on your disk, then try again.";
  answer({
    app_info: INFO,
    save_choices: () => {
      // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the core does
      throw refusal;
    },
  });
  const about = await openAbout();
  const box = await about.findByRole("checkbox", { name: "Look for updates once a day" });
  await ready(box);
  fireEvent.click(box);
  expect(await about.findByText(refusal)).toBeTruthy();
  expect(box).toHaveProperty("checked", true);
});

test("shows the licences in the place of About, and comes back to the same button", () => {
  answer({ app_info: INFO });
  openPage("About");
  const open = () => fireEvent.click(screen.getByRole("button", { name: "Open-source licences" }));
  const headings = () =>
    screen.getAllByRole("heading", { level: 1 }).map(({ textContent }) => textContent);
  const pages = within(screen.getByRole("navigation", { name: "Settings" }));
  const about = pages.getByRole("button", { name: "About" });

  open();
  expect(headings()).toEqual(["The licences"]);
  // They have no entry of their own there.
  expect(about.getAttribute("aria-current")).toBe("page");
  expect(pages.queryByRole("button", { name: /licences/ })).toBeNull();

  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  expect(headings()).toEqual(["About"]);
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Open-source licences" }));

  // The navigation leads away from it too. Then the keyboard stays there.
  open();
  about.focus();
  fireEvent.click(about);
  expect(headings()).toEqual(["About"]);
  expect(document.activeElement).toBe(about);
  open();
  fireEvent.click(pages.getByRole("button", { name: "Doctor" }));
  expect(headings()).toEqual(["Doctor"]);
});

test("adds a note for one app, and takes it away again", async () => {
  const calls = answer({ app_info: INFO });
  openPage("Instructions");
  const notes = await card("Notes for one app");
  const add = notes.getByRole("button", { name: "Add a note" });
  await ready(add);
  fireEvent.click(add);
  const save = notes.getByRole("button", { name: "Save the note" });
  expect(save).toHaveProperty("disabled", true);
  fireEvent.change(notes.getByLabelText("App"), { target: { value: " Gmail " } });
  fireEvent.change(notes.getByLabelText("What to do there"), {
    target: { value: "Show me the draft first" },
  });
  fireEvent.click(save);
  const remove = { name: "Remove the note for Gmail: Show me the draft first" };
  const button = await notes.findByRole("button", remove);
  const note = { app: "Gmail", note: "Show me the draft first" };
  expect(saved(calls)).toEqual([{ ...CHOICES, appNotes: [note] }]);
  fireEvent.click(button);
  await vi.waitFor(() => {
    expect(notes.queryByRole("button", remove)).toBeNull();
  });
  expect(saved(calls).at(-1)).toEqual(CHOICES);
});

test("chooses how it looks and how long the history is kept", async () => {
  const calls = answer({ app_info: INFO, history: PAST, export_history: "tasks.csv" });
  render(<SettingsWindow />);
  const dark = await screen.findByRole("radio", { name: "Dark" });
  await ready(dark);
  fireEvent.click(dark);
  await vi.waitFor(() => {
    expect(saved(calls)).toEqual([{ ...CHOICES, appearance: "dark" }]);
  });

  fireEvent.click(screen.getByRole("button", { name: "History" }));
  const keep = await screen.findByLabelText("Keep it for");
  fireEvent.change(keep, { target: { value: "30" } });
  await vi.waitFor(() => {
    expect(saved(calls).at(-1)).toEqual({ ...CHOICES, appearance: "dark", historyDays: 30 });
  });

  // Finds one by its words, or by how it ended.
  await screen.findByText("Reply to Ana");
  fireEvent.change(screen.getByLabelText("Search your tasks"), { target: { value: "bill" } });
  expect(screen.getAllByRole("listitem")).toHaveLength(1);
  fireEvent.click(screen.getByRole("radio", { name: "Done" }));
  expect(screen.getByText(/Nothing fits that/)).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Search your tasks"), { target: { value: "" } });
  expect(screen.getAllByRole("listitem")).toHaveLength(2);
  fireEvent.click(screen.getByRole("button", { name: "Export as a table" }));
  expect(await screen.findByText("Saved as tasks.csv")).toBeTruthy();
});

test("runs all checks that need nobody, one after the other, and counts them", async () => {
  const good: Report = { passed: true, summary: "Good.", items: [], pictures: [] };
  const calls = answer({
    ...{ app_info: INFO, doctor_status: STATUS, check_capture: good, check_controls: good },
    ...{ check_overlay: good, check_microphone: { ...good, passed: false }, check_speech: good },
  });
  openDoctor();
  fireEvent.click(screen.getByRole("button", { name: "Run the checks" }));
  expect(await screen.findByText("4 of 5 checks passed")).toBeTruthy();
  const checks = named(calls).filter((name) => name.startsWith("check_"));
  expect(checks).toEqual([
    ...["check_capture", "check_controls", "check_overlay", "check_microphone", "check_speech"],
  ]);
});

test("leads through the first steps, and allows nothing before they agree", async () => {
  const calls = answer({
    ...{ app_info: INFO, is_welcomed: false, set_welcomed: null, agree: null },
    doctor_status: { permissions: [], blockedWindows: [] },
    models_status: {
      ...{ providers: [], roles: {}, serverAddress: null, speechHere: { model: null } },
    },
  });
  render(<SettingsWindow />);
  fireEvent.click(await screen.findByRole("button", { name: "Get started" }));
  expect(document.activeElement).toBe(screen.getByRole("heading", { name: "What Sky-Dev sees" }));
  const agree = screen.getByRole("button", { name: "I agree" });
  expect(agree).toHaveProperty("disabled", true);
  expect(named(calls)).not.toContain("agree");
  fireEvent.click(screen.getByRole("checkbox", { name: /^I understand what is captured/ }));
  fireEvent.click(agree);
  await screen.findByRole("heading", { name: "What your computer has to allow" });
  expect(named(calls).filter((name) => name === "agree")).toHaveLength(1);

  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  await screen.findByRole("heading", { name: "Connect a model" });
  // Nothing of it has to be done now.
  fireEvent.click(screen.getByRole("button", { name: "Later" }));
  await screen.findByRole("heading", { name: "Give it a name" });
  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  await screen.findByRole("heading", { name: "Connect a model" });
  expect(named(calls)).not.toContain("set_welcomed");
  fireEvent.click(screen.getByRole("button", { name: "Skip setup" }));
  expect(await screen.findByRole("heading", { name: "General" })).toBeTruthy();
  expect(named(calls)).toContain("set_welcomed");
});

test("asks about more than the essentials if the user wants that", async () => {
  const calls = answer({ app_info: INFO, set_asks: null, set_caution: null });
  openPage("Modes & safety");
  const asks = await card("Always ask before");
  const box = (name: string) => asks.getByRole("checkbox", { name });
  await ready(box("Sending"));
  const isOn = () => asks.getAllByRole("checkbox").map((box) => (box as HTMLInputElement).checked);
  // Payments and passwords come first, and cannot be switched off.
  expect(isOn()).toEqual([true, true, false, false, false, false]);
  for (const name of ["Payments", "Passwords and codes"])
    expect(box(name)).toHaveProperty("disabled", true);

  fireEvent.click(box("Sending"));
  const asked = { send: true, delete: false, close: false, shell: false };
  await vi.waitFor(() => {
    expect(calls).toContainEqual(["set_asks", { asks: asked }]);
  });

  // The other levels decide by themselves.
  for (const [level, on] of [
    [/^Before sensitive steps/, [true, true, true, true, false, true]],
    [/^Before every risky step/, [true, true, true, true, true, true]],
    [/^Never/, [true, true, false, false, false, false]],
  ] as const) {
    fireEvent.click(screen.getByRole("radio", { name: level }));
    await vi.waitFor(() => {
      expect(isOn()).toEqual(on);
    });
    expect(box("Sending")).toHaveProperty("disabled", true);
  }
});

test("changes a note for one app where it stands", async () => {
  const calls = answer({ app_info: INFO });
  const notes = [
    { app: "Gmail", note: "Show me the draft" },
    { app: "Word", note: "Use British English" },
  ];
  preferences.appNotes = notes;
  openPage("Instructions");
  fireEvent.click(await screen.findByRole("button", { name: /^Change the note for Gmail/ }));
  const words = screen.getByRole("textbox", { name: "What to do there" });
  expect(words).toHaveProperty("value", "Show me the draft");
  fireEvent.change(words, { target: { value: "Never send by yourself" } });
  fireEvent.click(screen.getByRole("button", { name: "Save the note" }));
  await vi.waitFor(() => {
    expect(saved(calls).at(-1)?.appNotes).toEqual([
      { app: "Gmail", note: "Never send by yourself" },
      notes[1],
    ]);
  });
});
