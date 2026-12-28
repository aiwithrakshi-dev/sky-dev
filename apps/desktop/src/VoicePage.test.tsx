import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";

import type { Language, Preferences, VoiceOptions, VoiceStatus } from "./ipc";
import { General } from "./General";
import { NamePage } from "./NamePage";
import { VoicePage } from "./VoicePage";

/** What the core has saved. */
let voice: VoiceStatus;
let language: Language;

/** Answers each command, and returns the commands that were called. */
function answer(answers: Record<string, unknown>) {
  language = "english";
  voice = {
    shortcut: "Ctrl+Space",
    shortcutName: "Ctrl+Space",
    keysByLabel: true,
    shortcutProblem: null,
    name: "",
    shortName: "Sky-Dev",
    call: "",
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
      if (command === "preferences") return { language };
      if (command === "microphones") return ["Headset"];
      if (command === "starts_at_login") return false;
      if (command === "voice_status") return structuredClone(voice);
      if (command === "left_out_today") return answers[command] ?? NOTHING_LEFT_OUT;
      if (command === "save_choices") {
        ({ language } = (payload as { choices: Preferences }).choices);
        return (payload as { choices: Preferences }).choices;
      }
      if (!(command in answers)) throw new Error(`${command} is not answered`);
      const given = answers[command];
      const result: unknown =
        typeof given === "function" ? (given as (payload: unknown) => unknown)(payload) : given;
      if (command === "set_voice_options" || command === "set_ear") Object.assign(voice, payload);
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

const NOTHING_LEFT_OUT = {
  somebodyElse: 0,
  itsOwnVoice: 0,
  noSpeech: 0,
  onlyThanks: 0,
  tooLate: 0,
};

const named = (calls: [string, unknown][]) => calls.map(([name]) => name);
const card = async (name: string) => within(await screen.findByRole("region", { name }));
/** Waits until it can be used, which is when the core has said what is saved. */
const ready = (control: HTMLElement) =>
  vi.waitFor(() => {
    expect(control).toHaveProperty("disabled", false);
  });
const refuse = (message: string) => () => {
  // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the core does
  throw message;
};

/** Starts to wait for the keys of a new talk shortcut. */
async function changeShortcut() {
  const change = await screen.findByRole("button", { name: "Change the talk shortcut" });
  await vi.waitFor(() => {
    expect(change).toHaveProperty("disabled", false);
  });
  fireEvent.click(change);
  return screen.findByLabelText("New talk shortcut");
}

/** The talk shortcut, as a screen reader reads it. */
const keys = () => screen.getByText("Ctrl").parentElement?.parentElement?.textContent;

afterEach(() => {
  cleanup();
  clearMocks();
});

test("speaks one language, and says who turns speech into text in it", async () => {
  const calls = answer({});
  const onModels = vi.fn();
  render(<VoicePage onModels={onModels} />);
  const part = await card("Language");
  const kannada = part.getByRole("radio", { name: "ಕನ್ನಡ Kannada" });
  await ready(kannada);
  expect(part.getByRole("radio", { name: "English" })).toHaveProperty("checked", true);
  expect(part.getByRole("radio", { name: "हिन्दी Hindi" })).toHaveProperty("checked", false);
  expect(part.getByText("What you say is turned into text by this computer.")).toBeTruthy();

  const problem = "The speech model on this computer does not know Kannada well enough.";
  voice.hearing = { by: null, problem };
  fireEvent.click(kannada);
  expect(await part.findByText(problem)).toBeTruthy();
  expect(kannada).toHaveProperty("checked", true);
  expect(calls).toContainEqual(["save_choices", { choices: { language: "kannada" } }]);
  fireEvent.click(part.getByRole("button", { name: "Open Providers & models" }));
  expect(onModels).toHaveBeenCalled();
});

test("gets a name, opens by it, and tries it out", async () => {
  let heard: (message: string) => void = () => undefined;
  const calls = answer({
    // The first name also turns on that it opens by it.
    save_name: ({ name }: { name: string }) => {
      Object.assign(voice, { name, shortName: "Jarvis", call: name, hearsName: true });
      return "Saved.";
    },
    try_name: () =>
      new Promise((resolve) => {
        heard = resolve;
      }),
  });
  render(<NamePage />);
  const part = await card("Its name");
  const field = part.getByLabelText("What you call it");
  await ready(field);
  const listens = part.getByRole("checkbox", { name: "Open when I say its name" });
  // Without a name there is nothing to listen for.
  expect(listens).toHaveProperty("disabled", true);
  expect(part.getByRole("button", { name: "Try the name" })).toHaveProperty("disabled", true);
  const save = part.getByRole("button", { name: "Save the name" });
  expect(save).toHaveProperty("disabled", true);

  fireEvent.change(field, { target: { value: " Hey Jarvis " } });
  fireEvent.click(save);
  expect(await part.findByText("Saved.")).toBeTruthy();
  expect(calls).toContainEqual(["save_name", { name: "Hey Jarvis" }]);
  expect(field).toHaveProperty("value", "Hey Jarvis");
  expect(listens).toHaveProperty("checked", true);

  fireEvent.click(part.getByRole("button", { name: "Try the name" }));
  expect(await part.findByText("Say “Hey Jarvis” now.")).toBeTruthy();
  heard("It heard you.");
  expect(await part.findByText("It heard you.")).toBeTruthy();
  expect(part.queryByText("Say “Hey Jarvis” now.")).toBeNull();
});

test.each([
  [
    { name: "Hey Jarvis", shortName: "Jarvis", call: "Hey Jarvis" },
    "Say “Hey Jarvis” to open it, in any app. Say “Bye Jarvis” to close it.",
  ],
  [
    { name: "Nexus", shortName: "Nexus", call: "Hey Nexus" },
    "Say “Hey Nexus” to open it, in any app. Say “Bye Nexus” to close it. “Nexus” by itself works too, but not as surely.",
  ],
  // Only the core knows all greetings.
  [
    { name: "Yo Jarvis", shortName: "Jarvis", call: "Yo Jarvis" },
    "Say “Yo Jarvis” to open it, in any app. Say “Bye Jarvis” to close it.",
  ],
])("says how to call $name", async (names, words) => {
  answer({});
  Object.assign(voice, names, { hearsName: true });
  render(<NamePage />);
  const part = await card("Its name");
  expect(await part.findByText(words)).toBeTruthy();
});

test("does not say that its name opens it while it does not listen for that", async () => {
  answer({ set_voice_options: null });
  Object.assign(voice, { name: "Nexus", shortName: "Nexus", call: "Hey Nexus" });
  render(<NamePage />);
  const part = await card("Its name");
  const listens = part.getByRole("checkbox", { name: "Open when I say its name" });
  await ready(listens);
  expect(part.getByText("Say “Bye Nexus” to close it.")).toBeTruthy();
  expect(screen.queryByText(/open it by its name/)).toBeNull();

  fireEvent.click(listens);
  expect(await part.findByText(/^Say “Hey Nexus” to open it/)).toBeTruthy();
  expect(screen.getByText(/open it by its name/)).toBeTruthy();
});

test("hears its name more easily for somebody who says it in their own way", async () => {
  const calls = answer({ set_ear: null });
  Object.assign(voice, { name: "Hey Jarvis", hearsName: true });
  render(<NamePage />);
  const part = await card("Its name");
  const keen = part.getByRole("radio", { name: "Easily" });
  await ready(keen);
  expect(part.getByRole("radio", { name: "Normally" })).toHaveProperty("checked", true);
  fireEvent.click(keen);
  await vi.waitFor(() => {
    expect(keen).toHaveProperty("checked", true);
  });
  expect(calls).toContainEqual(["set_ear", { ear: "keen" }]);
});

test("says what is wrong with a name, and keeps what was typed", async () => {
  const refusal = "“Hello” is said too often. Put another word with it.";
  answer({ save_name: refuse(refusal) });
  Object.assign(voice, {
    name: "Nexus",
    hearsName: true,
    nameProblem: "No microphone is allowed.",
  });
  render(<NamePage />);
  const part = await card("Its name");
  expect((await part.findByRole("alert")).textContent).toBe("No microphone is allowed.");
  const field = part.getByLabelText("What you call it");
  fireEvent.change(field, { target: { value: "Hello" } });
  // It would try the name that is saved, and not this one.
  expect(part.getByRole("button", { name: "Try the name" })).toHaveProperty("disabled", true);
  fireEvent.click(part.getByRole("button", { name: "Save the name" }));
  expect(await part.findByText(refusal)).toBeTruthy();
  expect(field).toHaveProperty("value", "Hello");
});

test("takes a key and a voice ID of ElevenLabs, and speaks to test them", async () => {
  const calls = answer({
    paste_key: () => {
      voice.hasKey = true;
      return "Connected.";
    },
    save_voice: ({ id }: { id: string }) => {
      voice.voice = { id, name: "Priya" };
      return "Priya has said a sentence.";
    },
    forget_voice: () => {
      voice.voice = null;
      return null;
    },
  });
  render(<NamePage />);
  const part = await card("Its voice");
  expect(part.getByText(/speaks with the voice of your computer/)).toBeTruthy();
  // What goes to ElevenLabs is said before there is a key.
  expect(part.getByText(/gets the text of everything.*keeps both in the USA/)).toBeTruthy();
  const field = part.getByLabelText("Voice ID");
  const test = part.getByRole("button", { name: "Save and test" });
  expect(field).toHaveProperty("disabled", true);
  expect(test).toHaveProperty("disabled", true);

  fireEvent.click(part.getByRole("button", { name: "Paste key for ElevenLabs" }));
  expect(await part.findByText("Key saved")).toBeTruthy();
  expect(calls).toContainEqual(["paste_key", { provider: "elevenLabs" }]);
  fireEvent.change(field, { target: { value: " K9wMnqOxfnDmtKBIH8oT " } });
  fireEvent.click(test);
  expect(await part.findByText("Priya has said a sentence.")).toBeTruthy();
  expect(calls).toContainEqual(["save_voice", { id: "K9wMnqOxfnDmtKBIH8oT" }]);
  expect(part.getByText("Sky-Dev speaks with Priya from ElevenLabs.")).toBeTruthy();
  expect(field).toHaveProperty("value", "K9wMnqOxfnDmtKBIH8oT");

  fireEvent.click(part.getByRole("button", { name: "Use my computer’s voice" }));
  expect(await part.findByText(/the voice of your computer again/)).toBeTruthy();
  expect(field).toHaveProperty("value", "");
  expect(part.queryByRole("button", { name: "Use my computer’s voice" })).toBeNull();
});

test("chooses from the voices in the account", async () => {
  let voices = [{ id: "a1", name: "Priya", about: "Warm, Indian, female" }];
  answer({
    list_voices: () => voices,
    save_voice: refuse("This voice needs a paid plan. Choose one that you have made yourself."),
  });
  voice.hasKey = true;
  render(<NamePage />);
  const part = await card("Its voice");
  const choose = part.getByRole("button", { name: "Choose from my voices" });
  await ready(choose);
  fireEvent.click(choose);
  const list = await part.findByLabelText("My voices");
  expect(within(list).getByRole("option", { name: "Priya – Warm, Indian, female" })).toBeTruthy();
  fireEvent.change(list, { target: { value: "a1" } });
  expect(part.getByLabelText("Voice ID")).toHaveProperty("value", "a1");
  fireEvent.click(part.getByRole("button", { name: "Save and test" }));
  expect(await part.findByText(/needs a paid plan\. Choose/)).toBeTruthy();
  expect(part.getByLabelText("Voice ID")).toHaveProperty("value", "a1");

  voices = [];
  fireEvent.click(choose);
  expect(await part.findByText(/no voices in your account yet/)).toBeTruthy();
});

test("has a switch for each way of talking, and saves them together", async () => {
  const calls = answer({ set_voice_options: null });
  render(<NamePage />);
  const part = await card("Talking");
  let options: VoiceOptions = {
    ...{ hearsName: false, whileWorking: true, speaks: true },
    ...{ talksOver: false, showsAsleep: true },
  };
  for (const [name, option] of [
    ["Say answers aloud", "speaks"],
    ["Let me talk over it", "talksOver"],
    ["Show it in the corner while it sleeps", "showsAsleep"],
  ] as const) {
    const box = part.getByRole("checkbox", { name });
    await ready(box);
    expect(box, name).toHaveProperty("checked", options[option]);
    options = { ...options, [option]: !options[option] };
    fireEvent.click(box);
    await vi.waitFor(() => {
      expect(box, name).toHaveProperty("checked", options[option]);
    });
    expect(calls).toContainEqual(["set_voice_options", options]);
  }
});

test("two switches one right after the other do not take each other back", async () => {
  answer({ set_voice_options: null });
  render(<NamePage />);
  const part = await card("Talking");
  const speaks = part.getByRole("checkbox", { name: "Say answers aloud" });
  const over = part.getByRole("checkbox", { name: "Let me talk over it" });
  await ready(speaks);
  fireEvent.click(speaks);
  await vi.waitFor(() => {
    expect(voice.speaks).toBe(false);
  });
  fireEvent.click(over);
  await vi.waitFor(() => {
    expect(voice).toMatchObject({ speaks: false, talksOver: true });
  });
});

test("reads a new talk shortcut by what is printed on the key", async () => {
  const calls = answer({ hold_talk_shortcut: null, set_talk_shortcut: null });
  render(<General onWelcome={() => undefined} onAbout={() => undefined} />);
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
  await vi.waitFor(() => {
    expect(keys()).toBe("Ctrl+Alt+Z");
  });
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
  const calls = answer({ hold_talk_shortcut: null, set_talk_shortcut: null });
  voice.keysByLabel = false;
  render(<General onWelcome={() => undefined} onAbout={() => undefined} />);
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
  render(<General onWelcome={() => undefined} onAbout={() => undefined} />);
  fireEvent.keyDown(await changeShortcut(), { key: "c", code: "KeyC", keyCode: 67, ctrlKey: true });
  expect(await screen.findByText(refusal)).toBeTruthy();
  expect(keys()).toBe("Ctrl+Space");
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
  answer({});
  voice.shortcutProblem = "Another app or the system already uses Ctrl+Space.";
  render(<General onWelcome={() => undefined} onAbout={() => undefined} />);
  expect((await screen.findByRole("alert")).textContent).toContain("already uses Ctrl+Space");
});

test("learns the voice of the user from three sentences", async () => {
  let reads = 0;
  const calls = answer({
    teach_voice: ({ sentence }: { sentence: number }) => {
      reads += 1;
      // The second one goes wrong once.
      if (reads === 2) refuse("That was too short. Read the whole sentence in one go.")();
      if (sentence === 2) Object.assign(voice, { knowsMe: true, onlyMe: true });
      return sentence === 2;
    },
    set_only_me: ({ onlyMe }: { onlyMe: boolean }) => {
      voice.onlyMe = onlyMe;
      return null;
    },
    forget_my_voice: () => {
      Object.assign(voice, { knowsMe: false, onlyMe: false });
      return null;
    },
  });
  render(<VoicePage onModels={() => undefined} />);
  const mine = await card("Your voice");
  const start = mine.getByRole("button", { name: "Teach it my voice" });
  await ready(start);
  fireEvent.click(start);
  const read = () => fireEvent.click(mine.getByRole("button", { name: "Read it" }));
  expect(mine.getByText(/^This is my voice/)).toBeTruthy();
  read();
  expect(await mine.findByText(/^Sentence 2 of 3/)).toBeTruthy();
  read();
  expect(await mine.findByText(/That was too short/)).toBeTruthy();
  read();
  expect(await mine.findByText(/^Sentence 3 of 3/)).toBeTruthy();
  read();
  expect(await mine.findByText(/listens only to you/)).toBeTruthy();
  const sent = calls.filter(([name]) => name === "teach_voice").map(([, payload]) => payload);
  expect(sent).toEqual([0, 1, 1, 2].map((sentence) => ({ sentence })));

  const only = await mine.findByRole("checkbox", { name: "Listen only to me" });
  expect(only).toHaveProperty("checked", true);
  fireEvent.click(only);
  await vi.waitFor(() => {
    expect(calls).toContainEqual(["set_only_me", { onlyMe: false }]);
  });
  const forget = mine.getByRole("button", { name: "Forget my voice" });
  await ready(forget);
  fireEvent.click(forget);
  expect(await mine.findByText(/^Your voice is forgotten/)).toBeTruthy();
  expect(mine.queryByText(/listens only to you/)).toBeNull();
  expect(await mine.findByRole("button", { name: "Teach it my voice" })).toBeTruthy();
});

test("shows how much was left out today, and why", async () => {
  answer({ left_out_today: { ...NOTHING_LEFT_OUT, somebodyElse: 12, onlyThanks: 3 } });
  render(<VoicePage onModels={() => undefined} />);
  const leftOut = await card("Left out today");
  expect(leftOut.getByText("15")).toBeTruthy();
  expect(leftOut.getByText("Another voice, or the rest of the room")).toBeTruthy();
  expect(leftOut.getByText("Only a thank you")).toBeTruthy();
  // What has not happened is not there.
  expect(leftOut.queryByText("Its own voice")).toBeNull();
});
