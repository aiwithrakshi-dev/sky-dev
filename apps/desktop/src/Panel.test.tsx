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

const NO_USE = {
  requests: 0,
  inputTokens: 0,
  outputTokens: 0,
  nanodollars: 0,
  unpricedRequests: 0,
};
/** For a question about no single step. */
const NO_PLACE = { app: "", window: "", risk: null };
const AT_A_SHOP = { app: "Chrome", window: "Your basket", risk: "pay" } as const;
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
const WORKING: Task = { ...IDLE, phase: "working", request: "Reply to Ana", activity: "Planning…" };
const NOTHING_MISSING: DoctorStatus = { permissions: [], blockedWindows: [] };
/** Awake, and it hears the user. */
const QUIET: Voice = {
  awake: true,
  state: "listening",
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

/** Stands in for the core, and returns the commands that were called. */
function core(status: Partial<PanelStatus> = {}, commands: Record<string, () => unknown> = {}) {
  const calls: [string, unknown][] = [];
  const answer: PanelStatus = {
    name: "Jarvis",
    task: IDLE,
    missing: null,
    receivers: ["Anthropic"],
    planner: "Anthropic",
    speech: "OpenAI",
    speechHere: false,
    voiceBy: null,
    voice: QUIET,
    shortcut: "Ctrl+Space",
    update: null,
    allowed: true,
    hears: true,
    mode: "control",
    caution: "essentials",
    asks: { send: false, delete: false, close: false, shell: false },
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
/** What the core says about listening and speaking. */
const hear = (voice: Partial<Voice>) => act(() => emit("voice", { ...QUIET, ...voice }));
const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const type = (label: string, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
/** The core has answered, and the page is there. It listens to the core a moment later. */
const ready = async () => {
  await screen.findByRole("heading", { level: 1 });
  await act(() => new Promise((done) => setTimeout(done, 10)));
};
const askForLine = () => act(() => emit("type"));
const line = () => screen.queryByRole("textbox");
const enter = async () => {
  await act(async () => {
    fireEvent.keyDown(screen.getByRole("textbox"), { key: "Enter" });
    await Promise.resolve();
  });
};
const escape = () => fireEvent.keyDown(document.body, { key: "Escape" });
const captions = () => screen.queryByRole("region", { name: "Captions" });
/** What a screen reader finds in something. */
function textIn(node: Node | null | undefined): string {
  if (node instanceof Element && node.getAttribute("aria-hidden") === "true") return "";
  if (!node?.hasChildNodes()) return node?.textContent ?? "";
  return [...node.childNodes].map(textIn).join("");
}
/** The card with a question. */
const asks = (question: string) => screen.queryByRole("region", { name: question });
const langOf = (text: string) => screen.getByText(text).closest("[lang]")?.getAttribute("lang");
const pass = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

afterEach(async () => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  cleanup();
  // The pages stop listening a moment after they are gone.
  await new Promise((done) => setTimeout(done));
  clearMocks();
});

test("shows nothing until there is something to show, and has no buttons for the microphone", async () => {
  core();
  render(<Panel />);
  await ready();
  expect(screen.queryByRole("region")).toBeNull();
  expect(screen.queryByRole("button")).toBeNull();
  expect(line()).toBeNull();
  await show(WORKING);
  await hear({ speaking: true, said: "I am on it." });
  expect(screen.queryByRole("button")).toBeNull();
});

test("the window is as high as the card, and away without one", async () => {
  // The test environment has no layout: a card is as high as it has letters.
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (
    this: HTMLElement,
  ) {
    return this.textContent.length;
  });
  const { calls } = core();
  const heights = () =>
    calls
      .filter(([name]) => name === "fit_panel")
      .map(([, args]) => (args as { height: number }).height);
  render(<Panel />);
  await ready();
  expect(heights()).toEqual([0]);
  await hear({ note: "Say a little more." });
  await vi.waitFor(() => {
    expect(heights().at(-1)).toBeGreaterThan(0);
  });
  await hear({});
  await vi.waitFor(() => {
    expect(heights().at(-1)).toBe(0);
  });
});

test("points to the settings while no model is chosen, and takes nothing until then", async () => {
  const { calls } = core({ missing: "Choose a Planner model first.", allowed: false });
  render(<Panel />);
  expect(await screen.findByText("Choose a Planner model first.")).toBeTruthy();
  // There is nothing to say to it yet.
  await askForLine();
  expect(line()).toBeNull();
  press("Open Settings");
  expect(calls).toContainEqual(["open_settings", { page: "Providers & models" }]);
});

test("notices by itself what is set up in the settings", async () => {
  const { answer } = core({ missing: "Choose a Planner model first.", allowed: false });
  vi.useFakeTimers();
  render(<Panel />);
  await pass(0);
  expect(screen.getByText("Choose a Planner model first.")).toBeTruthy();
  answer.missing = null;
  await pass(2000);
  expect(screen.getByRole("button", { name: "Allow" })).toBeTruthy();
  answer.allowed = true;
  await pass(2000);
  expect(screen.queryByRole("button")).toBeNull();
});

test("asks for nothing while it sleeps", async () => {
  const asleep: Voice = { ...QUIET, awake: false, state: "off" };
  core({ voice: asleep, missing: "Choose a Planner model first.", allowed: false });
  render(<Panel />);
  await ready();
  expect(screen.queryByRole("region")).toBeNull();
  expect(screen.queryByRole("button")).toBeNull();
  await hear({});
  expect(screen.getByText("Choose a Planner model first.")).toBeTruthy();
});

test("asks for permission once, and then starts what was typed", async () => {
  const { answer, calls, called } = core(
    { allowed: false, receivers: ["Anthropic", "OpenAI"] },
    {
      agree: () => {
        answer.allowed = true;
      },
    },
  );
  render(<Panel />);
  expect(await screen.findByText(/Send what it sees to Anthropic and OpenAI/)).toBeTruthy();
  expect(screen.getByText(/only asks before paying, signing in, shutting down/)).toBeTruthy();
  // The one permission is also for listening, and says who gets what is said.
  expect(screen.getByText(/What you say goes to OpenAI, which turns it into text\./)).toBeTruthy();
  expect(screen.getByText(/it also listens for that name all the time/)).toBeTruthy();

  // Nothing starts before the user allows it.
  await ready();
  await askForLine();
  type("What should Sky-Dev do?", "Reply to Ana");
  await enter();
  expect(await screen.findByText("Reply to Ana")).toBeTruthy();
  expect(called("start_task")).toBe(false);

  press("Allow");
  await vi.waitFor(() => {
    expect(calls).toContainEqual(["start_task", { text: "Reply to Ana" }]);
  });
  expect(screen.queryByRole("button", { name: "Allow" })).toBeNull();
});

test("says who gets the text of what it says aloud", async () => {
  const { answer } = core({ allowed: false });
  render(<Panel />);
  expect(await screen.findByText(/^Hear you/)).toBeTruthy();
  expect(screen.queryByText(/says aloud/)).toBeNull();
  cleanup();
  answer.voiceBy = "ElevenLabs";
  render(<Panel />);
  expect(await screen.findByText("Speak with a voice of ElevenLabs")).toBeTruthy();
  expect(
    screen.getByText("ElevenLabs gets the text of everything that it says aloud."),
  ).toBeTruthy();
});

test("who gets what can be read before Allow is pressed, without opening anything", async () => {
  core({ allowed: false, receivers: ["Anthropic", "OpenRouter"], voiceBy: "ElevenLabs" });
  render(<Panel />);
  await screen.findByRole("button", { name: "Allow" });
  for (const text of [
    "Send what it sees to Anthropic and OpenRouter",
    "Pictures of your screen, and what you ask. Nothing goes to us.",
    /What you say goes to OpenAI/,
    /^ElevenLabs gets the text/,
    /It never types passwords, and pressing Esc twice stops it\./,
  ]) {
    expect(screen.getByText(text).closest("details"), String(text)).toBeNull();
  }
  // The rest is one click away, such as which of them gets no pictures.
  const more = screen.getByText("What exactly is sent?").closest("details");
  expect(more?.textContent).toContain("The provider of your Decider model gets no pictures.");
  expect(more?.textContent).toContain("it also listens for that name all the time");

  // With only one provider there is nobody to tell apart.
  cleanup();
  core({ allowed: false });
  render(<Panel />);
  await screen.findByRole("button", { name: "Allow" });
  expect(screen.queryByText(/gets no pictures/)).toBeNull();
});

test("whoever does not allow it closes the agent", async () => {
  const { called } = core({ allowed: false });
  render(<Panel />);
  fireEvent.click(await screen.findByRole("button", { name: "Not now" }));
  expect(called("close_agent")).toBe(true);
});

test("the line to type in comes when it is asked for, and has the keyboard", async () => {
  const { calls, called } = core();
  render(<Panel />);
  await ready();
  await askForLine();
  const field = screen.getByLabelText("What should Sky-Dev do?");
  expect(document.activeElement).toBe(field);
  expect(screen.queryByRole("button")).toBeNull();
  fireEvent.change(field, { target: { value: "Reply to Ana" } });
  fireEvent.keyDown(field, { key: "Enter", shiftKey: true });
  expect(called("start_task")).toBe(false);
  await enter();
  expect(calls).toContainEqual(["start_task", { text: "Reply to Ana" }]);
  expect(field).toHaveProperty("value", "");

  // It makes room for the task. If it is asked for then, it changes the task.
  await show(WORKING);
  expect(line()).toBeNull();
  await askForLine();
  type("Change the task", "Shorter");
  await enter();
  expect(calls).toContainEqual(["tell_task", { text: "Shorter" }]);
  expect(line()).toBeNull();
});

test("whoever is typing when a task begins keeps the line, and the task waits", async () => {
  const { calls, called } = core();
  render(<Panel />);
  await ready();
  comeBack();
  await askForLine();
  type("What should Sky-Dev do?", "Remind Ana of dinner");
  await enter();
  // They go on while Sky-Dev still thinks about that.
  type("What should Sky-Dev do?", "Tell her that ei");
  // A guide clicks nowhere, so nothing takes the keyboard away from them.
  await show({ ...WORKING, mode: "guide" });
  await show(IDLE);
  expect(called("pause_task")).toBe(false);
  await show(WORKING);
  const field = screen.getByLabelText("Change the task");
  expect(field).toHaveProperty("value", "Tell her that ei");
  expect(document.activeElement).toBe(field);
  // Otherwise the rest would be typed into the app behind the card.
  expect(called("leave_line")).toBe(false);
  expect(called("pause_task")).toBe(true);
  type("Change the task", "Tell her that eight is fine");
  await enter();
  expect(calls).toContainEqual(["tell_task", { text: "Tell her that eight is fine" }]);
  expect(line()).toBeNull();
  expect(called("leave_line")).toBe(true);
});

test("whoever is not typing when a task begins does not hold it", async () => {
  const { called } = core();
  render(<Panel />);
  await ready();
  comeBack();
  await askForLine();
  type("What should Sky-Dev do?", "Remind Ana of dinner");
  await enter();
  // They go back to their app with Alt and Tab, and the line makes room.
  fireEvent.keyDown(document.body, { key: "Alt" });
  leave();
  await show(WORKING);
  expect(line()).toBeNull();
  expect(called("pause_task")).toBe(false);
});

test("a conversation can be typed line after line", async () => {
  core();
  render(<Panel />);
  await ready();
  await askForLine();
  type("What should Sky-Dev do?", "What is the capital of Karnataka?");
  await enter();
  await hear({ thinking: true, heard: "What is the capital of Karnataka?" });
  await hear({ said: "Bengaluru." });
  expect(line()).toBeTruthy();
  // It goes when the agent does.
  await hear({ awake: false, state: "off" });
  expect(line()).toBeNull();
});

test("Escape puts the line away, and closes the agent unless a task runs", async () => {
  const { called } = core();
  render(<Panel />);
  await ready();
  await show(WORKING);
  await askForLine();
  escape();
  expect(line()).toBeNull();
  expect(called("close_agent")).toBe(false);
  await show(IDLE);
  await askForLine();
  escape();
  expect(line()).toBeNull();
  expect(called("close_agent")).toBe(true);
});

test("the keyboard goes back to the app with the line, and with a question", async () => {
  const { calls } = core();
  render(<Panel />);
  await ready();
  const given = () => {
    const count = calls.filter(([name]) => name === "leave_line").length;
    calls.length = 0;
    return count;
  };
  // Escape in a guide. The card stays, and the next key is for the step.
  await show(GUIDING);
  await askForLine();
  expect(given()).toBe(0);
  escape();
  expect(given()).toBe(1);
  // What was typed is sent, and Sky-Dev works in the background.
  await show(IDLE);
  await askForLine();
  type("What should Sky-Dev do?", "Sort my downloads");
  await enter();
  expect(line()).toBeTruthy();
  expect(given()).toBe(0);
  await show({ ...WORKING, mode: "background" });
  expect(given()).toBe(1);
  // They have pressed a button of the card.
  const permission = {
    ...NO_PLACE,
    reason: "this may cost money",
    seconds: 30,
    onlyShows: false,
    number: null,
  };
  const buy = { id: 8, text: "Click “Buy now”", permission, theirs: null, budget: null };
  await show({ ...WORKING, question: buy });
  expect(given()).toBe(0);
  await show(WORKING);
  expect(given()).toBe(1);
  // They will say the answer, and go on in their app until then.
  const which = { id: 9, text: "Which Ana?", permission: null, theirs: null, budget: null };
  await show({ ...WORKING, question: which });
  escape();
  expect(line()).toBeNull();
  expect(given()).toBe(1);
  await show(WORKING);
  expect(given()).toBe(1);
  // They are typing something else, and it was answered aloud meanwhile.
  await show({ ...WORKING, question: { ...which, id: 10 } });
  type("Your answer", "Ana R");
  await show(WORKING);
  expect(screen.getByLabelText("Change the task")).toHaveProperty("value", "Ana R");
  expect(given()).toBe(0);
  // Whoever closes the agent goes on in their app as well.
  await show(IDLE);
  await askForLine();
  escape();
  expect(given()).toBe(1);
});

test("offers the line when it is awake and cannot hear", async () => {
  core();
  render(<Panel />);
  await ready();
  vi.useFakeTimers();
  // The microphone needs a moment to open, and that is no reason yet.
  await hear({ state: "off" });
  await pass(300);
  expect(line()).toBeNull();
  await hear({ state: "listening" });
  await pass(2000);
  expect(line()).toBeNull();

  await hear({ state: "off" });
  await pass(1000);
  expect(screen.getByLabelText("What should Sky-Dev do?")).toBeTruthy();
  // It may have closed the microphone itself, because it works.
  await show(WORKING);
  await pass(1000);
  expect(line()).toBeNull();
  await show(IDLE);
  await pass(1000);
  expect(line()).toBeTruthy();
  escape();
  await pass(2000);
  expect(line()).toBeNull();
});

test("the line stays when it hears again, if somebody is about to type", async () => {
  const { called } = core();
  render(<Panel />);
  await ready();
  vi.useFakeTimers();
  // Nobody has touched it, so it goes. The keyboard is somewhere else in the card.
  screen.getByRole("main").focus();
  await hear({ state: "off" });
  await pass(1000);
  expect(line()).toBeTruthy();
  await hear({});
  expect(line()).toBeNull();
  expect(called("leave_line")).toBe(false);

  // A key makes it listen again, and the next one is for the line as well.
  for (const begin of [
    () => {
      screen.getByRole("textbox").focus();
    },
    () => {
      type("What should Sky-Dev do?", "Reply");
    },
  ]) {
    await hear({ state: "off" });
    await pass(1000);
    act(begin);
    await hear({});
    await pass(1000);
    expect(line()).toBeTruthy();
    escape();
    await hear({ awake: false, state: "off" });
    await hear({});
    expect(line()).toBeNull();
    screen.getByRole("main").focus();
  }
});

test("tells the core now and then that somebody uses the card", async () => {
  const { calls } = core();
  render(<Panel />);
  await ready();
  vi.useFakeTimers();
  const signs = () => calls.filter(([name]) => name === "touch_card").length;
  const card = screen.getByRole("main");
  const move = (screenX: number) => {
    fireEvent.pointerMove(card, { screenX, screenY: 500 });
  };
  // The card has come up under a mouse that lies on a desk.
  for (const x of [100, 100, 101, 99, 102]) {
    move(x);
    await pass(10_000);
  }
  expect(signs()).toBe(0);
  move(110);
  expect(signs()).toBe(1);
  // Once every five seconds is enough.
  for (const x of [200, 300, 400]) {
    move(x);
    await pass(1000);
  }
  expect(signs()).toBe(1);
  await pass(2000);
  for (const use of [
    () => fireEvent.wheel(card),
    () => fireEvent.keyDown(card, { key: "PageDown" }),
    () => fireEvent.input(card),
  ]) {
    const before = signs();
    use();
    expect(signs()).toBe(before + 1);
    await pass(5000);
  }
  // It left, and is somewhere else when the card comes back.
  const before = signs();
  fireEvent.pointerLeave(document.documentElement);
  move(900);
  expect(signs()).toBe(before);
  // Nobody has to keep it awake while it sleeps.
  await hear({ awake: false, state: "off" });
  fireEvent.wheel(card);
  expect(signs()).toBe(before);
});

test("shows what the user said and what Sky-Dev says, until there was time to read it", async () => {
  core({ language: "kannada" });
  render(<Panel />);
  await ready();
  vi.useFakeTimers();
  const heard = "ಕರ್ನಾಟಕದ ರಾಜಧಾನಿ ಯಾವುದು?";
  const said = "ಬೆಂಗಳೂರು.";
  await hear({ heard, thinking: true, state: "understanding" });
  // As long as it thinks, the question stays.
  await pass(60_000);
  expect(langOf(heard)).toBe("kn");
  await hear({ heard, said, speaking: true });
  await pass(60_000);
  expect(langOf(said)).toBe("kn");
  expect(captions()?.closest("[role=status]")).toBeTruthy();

  // It has stopped speaking: 4 seconds, and 60 ms for each letter.
  await hear({ heard, said });
  const reading = 4000 + 60 * (heard.length + said.length);
  await pass(reading - 100);
  expect(screen.getByText(said)).toBeTruthy();
  await pass(200);
  expect(captions()).toBeNull();

  // The same answer to another question is there again.
  await hear({ state: "hearing" });
  await hear({ said });
  expect(screen.getByText(said)).toBeTruthy();
});

/**
 * What a screen reader says of its own accord: an alert as soon as it is there, and what
 * is new in a live region that was there before, or all of that if it counts as one piece.
 */
function screenReader() {
  const said: string[] = [];
  const watch = new MutationObserver((changes) => {
    const news = new Set<Node>();
    for (const { type, target, addedNodes } of changes) {
      for (const node of type === "childList" ? addedNodes : [target]) {
        if (node instanceof Element)
          for (const alert of node.querySelectorAll("[role=alert]")) news.add(alert);
        const region = node.parentElement?.closest("[role=alert], [role=status]");
        const isHidden = node.parentElement?.closest("[aria-hidden=true]") != null;
        if (region && !isHidden)
          news.add(region.getAttribute("aria-atomic") === "false" ? node : region);
      }
    }
    for (const node of news) if (textIn(node).trim()) said.push(textIn(node).trim());
  });
  watch.observe(document.body, { childList: true, characterData: true, subtree: true });
  return said;
}

test("a screen reader says each change, once", async () => {
  core();
  render(<Panel />);
  await ready();
  const said = screenReader();
  const heard = "Tell me about Mysuru";
  await hear({ heard, thinking: true });
  await hear({ heard, said: "It is a city." });
  await hear({ heard, said: "It is a city. It lies in Karnataka." });
  await hear({ heard, said: "It is a city. It lies in Karnataka. Many people visit it." });
  expect(said.splice(0)).toEqual([
    `You: ${heard}`,
    "It is a city.",
    "It lies in Karnataka.",
    "Many people visit it.",
  ]);

  await hear({ heard: "Write to Ana" });
  await show(WORKING);
  await show({ ...WORKING, steps: [OPEN_MAIL] });
  expect(said.splice(0)).toEqual(["You: Write to Ana", "Planning…", "Open Mail"]);
  // It comes up without the keyboard, so nobody would find it otherwise.
  const which = { id: 1, text: "Which Ana?", permission: null, theirs: null, budget: null };
  await show({ ...WORKING, question: which });
  expect(said.splice(0)).toEqual(["Which Ana?Say your answer, or type it below."]);

  vi.useFakeTimers();
  const permission = {
    ...NO_PLACE,
    reason: "it may cost money",
    seconds: 30,
    onlyShows: false,
    number: "4 7",
  };
  const buy = { id: 2, text: "Click “Buy now”", permission, theirs: null, budget: null };
  await show({ ...WORKING, question: buy });
  // Neither the seconds that go by nor the number, which is only for whoever sees it.
  await pass(5000);
  expect(screen.getByText("No answer in 25 seconds means no.")).toBeTruthy();
  expect(said).toEqual(["Click “Buy now”Sky-Dev asks because it may cost money."]);
});

test("a screen reader says the steps of a guide and how it ended", async () => {
  core({ mode: "guide" });
  render(<Panel />);
  await ready();
  await show({ ...GUIDING, phase: "working", steps: [], activity: "Planning…" });
  const said = screenReader();
  await show(GUIDING);
  expect(said.splice(0)).toContain("Schicke die Nachricht ab. Click the button “Send”");
  await show({
    ...GUIDING,
    phase: "ended",
    result: { worked: true, text: "It is sent.", seconds: 42 },
  });
  expect(said).toEqual(["It is sent."]);
});

test("nobody waits longer than 30 seconds for a long answer to go away", async () => {
  core();
  render(<Panel />);
  await ready();
  vi.useFakeTimers();
  await hear({ said: "word ".repeat(500) });
  await pass(29_000);
  expect(captions()).toBeTruthy();
  await pass(1100);
  expect(captions()).toBeNull();
});

test("captions stay while the pointer or the keyboard is on them", async () => {
  core();
  render(<Panel />);
  await ready();
  vi.useFakeTimers();
  for (const [come, go] of [
    [fireEvent.pointerEnter, fireEvent.pointerLeave],
    [fireEvent.focus, fireEvent.blur],
  ] as const) {
    await hear({ said: "Bengaluru." });
    const card = captions();
    if (!card) throw new Error("there are no captions");
    come(card);
    await pass(60_000);
    expect(captions()).toBeTruthy();
    go(card);
    await pass(5000);
    expect(captions()).toBeNull();
    await hear({});
  }
});

test("closing the agent puts the captions away, but not its farewell", async () => {
  core();
  render(<Panel />);
  await ready();
  await hear({ heard: "What time is it?", said: "It is ten." });
  await hear({ awake: false, state: "off", heard: "What time is it?", said: "It is ten." });
  expect(captions()).toBeNull();
  await hear({ heard: "Bye Jarvis" });
  await hear({ awake: false, state: "off", heard: "Bye Jarvis", said: "Goodbye." });
  expect(screen.getByText("Goodbye.")).toBeTruthy();
  expect(screen.queryByText("Bye Jarvis")).toBeNull();
});

test("shows a hint about listening", async () => {
  core();
  render(<Panel />);
  await ready();
  const note = "Say a little more, or hold Ctrl+Space while you speak.";
  await hear({ heard: "Open", note });
  expect(screen.getByText("Open")).toBeTruthy();
  expect(screen.getByText(note)).toBeTruthy();
  await hear({ state: "hearing" });
  expect(captions()).toBeNull();
});

const SEND: Step = {
  number: 2,
  description: "Click the button “Send”",
  purpose: "Schicke die Nachricht ab.",
  caution: null,
  deed: "click",
  theirs: false,
};
const OPEN_MAIL: Step = {
  number: 1,
  description: "Open Mail",
  purpose: "मेल खोलो",
  caution: null,
  deed: "open",
  theirs: false,
};

test("during a task it says which step it is at, or why it waits", async () => {
  const { answer } = core();
  render(<Panel />);
  await ready();
  await show(WORKING);
  expect(screen.getByText("Planning…")).toBeTruthy();
  await show({ ...WORKING, steps: [OPEN_MAIL] });
  expect(screen.getByText("Open Mail")).toBeTruthy();
  expect(screen.queryByText("Planning…")).toBeNull();
  await show({ ...WORKING, phase: "paused", continuesAlone: true });
  expect(screen.getByText("Paused while you use the computer.")).toBeTruthy();
  await show({ ...WORKING, phase: "paused" });
  expect(screen.getByText("Paused. Say “continue”, or click the agent.")).toBeTruthy();
  // Without a microphone, only what works. The same for the ways with a card of their own.
  await hear({ state: "off" });
  for (const mode of ["control", "preview", "guide"] as const) {
    await show({ ...WORKING, mode, phase: "paused" });
    expect(screen.getByText("Paused. Click the agent to go on."), mode).toBeTruthy();
  }
  const warning = "Sky-Dev cannot notice when you use the mouse.";
  await show({ ...WORKING, warning });
  expect(screen.getByText(warning)).toBeTruthy();

  // In another language, the words of the model are the ones to read.
  cleanup();
  answer.language = "hindi";
  render(<Panel />);
  await ready();
  await show({ ...WORKING, steps: [OPEN_MAIL] });
  expect(screen.getByText("मेल खोलो")).toBeTruthy();
});

test("says how a task has ended, once, and can try again", async () => {
  const { calls } = core();
  render(<Panel />);
  await ready();
  const wish = "Reply to Ana\nThen: Shorter";
  const text = "The reply is written, but it is not sent.";
  const ended: Task = { ...IDLE, phase: "ended", request: "Reply to Ana", wish, result: null };
  await show({ ...ended, result: { worked: false, text, seconds: 42 } });
  await hear({ said: `That did not work. ${text}`, speaking: true });
  expect(screen.getAllByText(new RegExp(text))).toHaveLength(1);
  press("Try again");
  await vi.waitFor(() => {
    expect(calls).toContainEqual(["start_task", { text: wish }]);
  });
  await show({ ...ended, result: { worked: true, text: "The reply is sent.", seconds: 42 } });
  expect(screen.getByText("The reply is sent.")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
});

test("what a task has left goes when they talk about something else", async () => {
  core();
  render(<Panel />);
  await ready();
  const ended: Task = { ...IDLE, phase: "ended", request: "Work out 12 times 34" };
  const right: Task = { ...ended, result: { worked: true, text: "408", seconds: 42 } };
  await show(right);
  expect(screen.getByText("408")).toBeTruthy();
  // The core tells that before it answers. The answer may well have the same words in it.
  await show({ ...right, isPast: true });
  const heard = "And what is 408 plus 1?";
  await hear({ heard, thinking: true });
  expect(textIn(captions())).toBe(`You: ${heard}`);
  await hear({ heard, said: "408 plus 1 is 409." });
  expect(textIn(captions())).toBe(`You: ${heard}408 plus 1 is 409.`);

  // Nor does it look as if the new question had failed.
  const failed: Task = {
    ...ended,
    result: { worked: false, text: "The model got stuck.", seconds: 42 },
  };
  await show(failed);
  expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
  await show({ ...failed, isPast: true });
  await hear({ heard: "How are you?", said: "Fine, thank you." });
  expect(textIn(captions())).toBe("You: How are you?Fine, thank you.");
  expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
});

test("a finished guide makes room for a single step", async () => {
  core();
  render(<Panel />);
  await ready();
  const result = { worked: true, text: "You have sent it.", seconds: 42 };
  const ended: Task = { ...GUIDING, phase: "ended", result };
  await show(ended);
  expect(screen.getByRole("button", { name: "Clear" })).toBeTruthy();
  // "Scroll down." Nothing may look as if it were still to be done.
  await show({ ...ended, result: null });
  expect(screen.queryByRole("region")).toBeNull();
});

test("what comes while the computer is locked waits for them", async () => {
  core();
  render(<Panel />);
  await ready();
  leave();
  vi.useFakeTimers();
  const asleep = { awake: false, state: "off" } as const;
  const text = "The bill is 40 euros.";
  const result = { worked: true, text, seconds: 42 };
  for (const mode of ["control", "preview"] as const) {
    const task: Task = { ...WORKING, mode, steps: [OPEN_MAIL] };
    await show(task);
    await hear({ ...asleep, locked: true });
    await show({ ...task, phase: "ended", result });
    await pass(600_000);
    // Now they are back, and read it.
    await hear(asleep);
    await pass(4000);
    expect(screen.getByText(text)).toBeTruthy();
    await pass(30_000);
    expect(screen.queryByText(text)).toBeNull();
    await hear({});
  }
});

test("a preview shows its steps, their dangers and the result", async () => {
  core();
  render(<Panel />);
  await ready();
  const caution = "Sky-Dev would ask you first, because this may send or publish something.";
  const steps = [OPEN_MAIL, { ...SEND, caution }];
  const preview: Task = { ...WORKING, mode: "preview", steps };
  await show(preview);
  expect(screen.getAllByRole("listitem")).toHaveLength(2);
  expect(screen.getByText(caution)).toBeTruthy();
  await show({ ...preview, phase: "paused", continuesAlone: true });
  expect(screen.getByText("Paused while you use the computer.")).toBeTruthy();
  press("Hide steps");
  expect(screen.queryByRole("listitem")).toBeNull();

  const result = { worked: true, text: "That is how it would go.", seconds: 42 };
  await show({ ...preview, phase: "ended", result });
  // It is read out as well, and stands there once.
  await hear({ said: result.text, speaking: true });
  expect(screen.getAllByText(result.text)).toHaveLength(1);
  expect(screen.getByText("This was a preview. Nothing was changed.")).toBeTruthy();
  press("Clear");
  expect(screen.queryByText(result.text)).toBeNull();
});

test("a finished preview goes with the agent, and one that ends later is shown", async () => {
  core();
  render(<Panel />);
  await ready();
  const preview: Task = { ...WORKING, mode: "preview", steps: [OPEN_MAIL] };
  const ended: Task = {
    ...preview,
    phase: "ended",
    result: { worked: true, text: "Done.", seconds: 42 },
  };
  await show(ended);
  await hear({ awake: false, state: "off" });
  expect(screen.queryByRole("region", { name: "Task" })).toBeNull();
  await hear({});
  await show(preview);
  await hear({ awake: false, state: "off" });
  await show(ended);
  expect(screen.getByText("Done.")).toBeTruthy();
});

test("what a task has left goes by itself, if the agent sleeps already", async () => {
  core();
  render(<Panel />);
  await ready();
  leave();
  vi.useFakeTimers();
  const asleep = { awake: false, state: "off" } as const;
  const task = () => screen.queryByRole("region", { name: "Task" });
  const text = "Stopped.";
  const ended: Task = { ...GUIDING, phase: "ended", result: { worked: false, text, seconds: 42 } };
  // "Bye Jarvis" in the middle of a guide: the agent goes first, and then the task ends.
  await show(GUIDING);
  await hear(asleep);
  await show(ended);
  const reading = 4000 + 60 * text.length;
  await pass(reading - 100);
  expect(task()).toBeTruthy();
  await pass(200);
  expect(task()).toBeNull();

  // Not while it speaks, and not while the pointer or the keyboard is on it.
  await show(GUIDING);
  await show(ended);
  const holds: [() => unknown, () => unknown][] = [
    [() => hear({ ...asleep, speaking: true }), () => hear(asleep)],
    [
      () => fireEvent.pointerEnter(task() ?? document.body),
      () => fireEvent.pointerLeave(task() ?? document.body),
    ],
    [comeBack, leave],
  ];
  for (const [begin, end] of holds) {
    await begin();
    await pass(60_000);
    expect(task()).toBeTruthy();
    await end();
  }
  await pass(reading + 100);
  expect(task()).toBeNull();

  // As long as it is awake, that is up to the user. Closing it puts that away.
  await hear({});
  await show(GUIDING);
  await show(ended);
  await pass(60_000);
  expect(task()).toBeTruthy();
});

test("says why it cannot listen, and offers what helps", async () => {
  const { calls, called } = core(
    {},
    { request_permission: () => "Open the sound settings yourself, then try again." },
  );
  render(<Panel />);
  await ready();
  await hear({ state: "off", problem: { text: "Sky-Dev found no microphone.", help: "retry" } });
  expect(screen.getByRole("alert").textContent).toBe("Sky-Dev found no microphone.");
  // Until then they can type.
  expect(screen.getByLabelText("What should Sky-Dev do?")).toBeTruthy();
  press("Try again");
  expect(called("listen")).toBe(true);

  await hear({ problem: { text: "Choose a Transcriber model first.", help: "settings" } });
  press("Open Settings");
  expect(calls).toContainEqual(["open_settings", { page: "Providers & models" }]);
  await hear({ problem: { text: "ElevenLabs does not accept the key.", help: "voice" } });
  press("Open Settings");
  expect(calls).toContainEqual(["open_settings", { page: "Voice" }]);

  const text = "The system keeps the microphone from Sky-Dev.";
  await hear({ problem: { text, help: "microphone" } });
  press("Open microphone settings");
  expect(calls).toContainEqual(["request_permission", { permission: "microphone" }]);
  expect(await screen.findByText(/Open the sound settings yourself/)).toBeTruthy();

  press("Not now");
  expect(screen.queryByText(text)).toBeNull();
  // The next time it is said again.
  await hear({});
  await hear({ problem: { text, help: "microphone" } });
  expect(screen.getByText(text)).toBeTruthy();
  await hear({ awake: false, problem: { text, help: "microphone" } });
  expect(screen.queryByText(text)).toBeNull();
});

test("“Not now” holds until it has listened again, or was closed", async () => {
  core();
  render(<Panel />);
  await ready();
  const problem = { text: "Sky-Dev found no microphone.", help: "retry" } as const;
  const card = () => screen.queryByText(problem.text);
  /** Each try begins without a problem, and ends with the same one. */
  const tryInVain = async () => {
    await hear({ state: "starting" });
    await hear({ state: "off", problem });
  };
  await tryInVain();
  expect(card()).toBeTruthy();
  press("Not now");
  expect(card()).toBeNull();
  // It tries by itself when a task begins, and again when that has a question.
  const question = { id: 6, text: "Which Ana?", permission: null, theirs: null, budget: null };
  for (const task of [WORKING, { ...WORKING, question }, IDLE]) {
    await show(task);
    await tryInVain();
    expect(card()).toBeNull();
  }
  // Something else that is wrong is news.
  await hear({ state: "off", problem: { text: "The system keeps it.", help: "microphone" } });
  expect(screen.getByText("The system keeps it.")).toBeTruthy();

  await hear({});
  await tryInVain();
  expect(card()).toBeTruthy();
  press("Not now");
  await hear({ awake: false, state: "off" });
  await tryInVain();
  expect(card()).toBeTruthy();
});

test("asks once before it listens, if it was allowed before it could hear", async () => {
  const { calls } = core({ hears: false });
  const names = () => calls.map(([name]) => name);
  render(<Panel />);
  await ready();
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
  core({ allowed: false, hears: false });
  render(<Panel />);
  await ready();
  await hear({ problem: { text: "Sky-Dev may not listen yet. Allow it first.", help: "agree" } });
  expect(screen.queryByText("Let Sky-Dev listen?")).toBeNull();
  expect(screen.getByText(/^Hear you/)).toBeTruthy();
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
  await ready();
  const question = { id: 7, text: "Which Ana?", permission: null, theirs: null, budget: null };
  await show({ ...WORKING, question });
  await hear({ said: "Which Ana?", speaking: true });
  // What is read out does not stand there twice.
  expect(screen.getAllByText("Which Ana?")).toHaveLength(1);
  type("Your answer", "Ana Ruiz");
  await enter();
  // The core knows which question is open.
  expect(calls).toContainEqual(["tell_task", { text: "Ana Ruiz" }]);
  press("Skip");
  expect(calls).toContainEqual(["answer", { id: 7, button: "no" }]);

  // Whoever says the answer needs no line. The next question brings it back.
  escape();
  expect(line()).toBeNull();
  await show({ ...WORKING, question: { ...question, id: 8 } });
  expect(line()).toBeTruthy();
});

test("there is nowhere to type a password", async () => {
  const { calls, called } = core();
  render(<Panel />);
  await ready();
  await show(WORKING);
  await askForLine();
  const field = screen.getByLabelText("Change the task");
  type("Change the task", "hunter");
  const text = "Please enter your password.";
  await show({
    ...WORKING,
    question: { id: 5, text, permission: null, theirs: "surely", budget: null },
  });
  expect(screen.getByText(text)).toBeTruthy();
  expect(field).toHaveProperty("disabled", true);
  expect(screen.getAllByRole("textbox")).toHaveLength(1);
  expect(screen.queryByText("It is no password or code")).toBeNull();
  // Also not by way of what was typed before.
  fireEvent.submit(field);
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
  expect(field).toHaveProperty("disabled", true);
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
  await ready();
  await show(WORKING);
  await askForLine();
  type("Change the task", "Send it to Bob, and not to Ana");
  await enter();
  expect(await screen.findByText(ended)).toBeTruthy();
  expect(screen.getByRole("textbox")).toHaveProperty("value", "Send it to Bob, and not to Ana");
});

test("asks about a single step that was said, while no task runs", async () => {
  const { calls } = core();
  render(<Panel />);
  await ready();
  const permission = {
    ...NO_PLACE,
    reason: "this may close something",
    seconds: 30,
    onlyShows: false,
    number: "4 7",
  };
  await show({
    ...IDLE,
    question: { id: 9, text: "Press alt+f4 in Notepad", permission, theirs: null, budget: null },
  });
  // A voice allows it as well, together with what only the card shows.
  expect(asks("Press alt+f4 in Notepad")?.textContent).toContain("say yes and 4 7");
  // There is nothing to type.
  expect(line()).toBeNull();
  press("Allow once");
  expect(calls).toContainEqual(["answer", { id: 9, button: "yes" }]);

  await show(IDLE);
  expect(asks("Press alt+f4 in Notepad")).toBeNull();
  await hear({
    heard: "close the window",
    note: "Done: Press alt+f4 in Notepad.",
  });
  expect(screen.getByText("close the window")).toBeTruthy();
  expect(screen.getByText("Done: Press alt+f4 in Notepad.")).toBeTruthy();
});

test("asks for permission with a time limit, and nothing is allowed by accident", async () => {
  const { calls } = core();
  render(<Panel />);
  await ready();
  vi.useFakeTimers();
  const permission = {
    ...AT_A_SHOP,
    reason: "this may cost money",
    seconds: 30,
    onlyShows: false,
    number: null,
  };
  await show({
    ...WORKING,
    question: { id: 8, text: "Click “Buy now”", permission, theirs: null, budget: null },
  });
  const card = asks("Pay for this?")?.textContent;
  expect(card).toContain("because this may cost money");
  for (const detail of ["AppChrome", "WindowYour basket", "ActionClick “Buy now”"])
    expect(card).toContain(detail);
  // Nobody can switch that off, so nothing leads there.
  expect(screen.queryByRole("button", { name: "Choose when it asks" })).toBeNull();
  // Nobody can do that with their voice.
  expect(card).not.toContain("your voice");
  // The card must not take the keyboard: Enter would then answer it.
  expect(document.activeElement?.tagName).not.toBe("BUTTON");
  await act(() => vi.advanceTimersByTimeAsync(5000));
  expect(screen.getByText("No answer in 25 seconds means no.")).toBeTruthy();
  // The phone rings, and they say “pause”.
  const question = { id: 8, text: "Click “Buy now”", permission, theirs: null, budget: null };
  await show({ ...WORKING, phase: "paused", question });
  await act(() => vi.advanceTimersByTimeAsync(60_000));
  expect(screen.getByText(/The question waits/)).toBeTruthy();
  await show({ ...WORKING, question });
  expect(screen.getByText("No answer in 25 seconds means no.")).toBeTruthy();
  // They click the agent, and it was a single step that was said. No task is paused then.
  await show({ ...IDLE, question, questionWaits: true });
  await act(() => vi.advanceTimersByTimeAsync(60_000));
  expect(screen.getByText(/The question waits/)).toBeTruthy();
  await show({ ...IDLE, question });
  expect(screen.getByText("No answer in 25 seconds means no.")).toBeTruthy();

  press("Deny");
  expect(calls).toContainEqual(["answer", { id: 8, button: "no" }]);
  press("Allow once");
  expect(calls).toContainEqual(["answer", { id: 8, button: "yes" }]);
});

test("asks whether a task goes on when the money for today is used up", async () => {
  const { calls, called } = core();
  render(<Panel />);
  await ready();
  const text = "Your budget for today is used up. Go on?";
  const budget = { limit: "$2.00", spent: "$2.03" };
  await show({ ...WORKING, question: { id: 11, text, permission: null, theirs: null, budget } });
  const card = within(screen.getByRole("region", { name: text }));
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
  await askForLine();
  type("Change the task", "Only the first one");
  expect(called("pause_task")).toBe(true);
  await enter();
  expect(calls).toContainEqual(["tell_task", { text: "Only the first one" }]);
});

test("typing makes Sky-Dev wait where it uses the computer", async () => {
  const { calls, called } = core();
  render(<Panel />);
  await ready();
  const typed = async (task: Task, text: string) => {
    await show(task);
    await askForLine();
    calls.length = 0;
    const line = screen.getByRole("textbox");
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
  const permission = {
    ...NO_PLACE,
    reason: "this may run a command",
    seconds: 30,
    onlyShows: true,
    number: null,
  };
  const shows = { id: 5, text: "Open Terminal", permission, theirs: null, budget: null };
  expect(await typed({ ...WORKING, mode: "guide", question: shows }, "No, the")).toBe(true);

  // A click into the line is how it begins.
  await show(WORKING);
  calls.length = 0;
  fireEvent.pointerDown(screen.getByRole("textbox"));
  expect(called("pause_task")).toBe(true);
});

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
  await ready();
  comeBack();

  // The button is there from the beginning, so that nothing moves later.
  await show({ ...GUIDING, phase: "working", steps: [], marks: false });
  expect(screen.getByRole("button", { name: "I did it" })).toHaveProperty("disabled", true);
  expect(screen.queryByRole("button", { name: "Clear marks" })).toBeNull();
  await show(GUIDING);
  expect(screen.getByText("Your turn")).toBeTruthy();
  // What the model says comes first, and what Sky-Dev marked is there as well.
  // It is read out too, and does not stand there twice.
  await hear({ said: "Schicke die Nachricht ab.", speaking: true });
  expect(screen.getAllByText("Schicke die Nachricht ab.")).toHaveLength(1);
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
  await askForLine();
  type("Ask about this step", "Which one?");
  await enter();
  expect(calls).toContainEqual(["tell_task", { text: "Which one?" }]);

  await show({ ...GUIDING, phase: "paused" });
  expect(screen.getByRole("button", { name: "I did it" })).toHaveProperty("disabled", true);
});

test("a password is not typed into the line at its own step", async () => {
  core({ mode: "guide" });
  render(<Panel />);
  await ready();
  const password = { ...SEND, deed: "type", theirs: true } as const;
  await show({ ...GUIDING, steps: [password] });
  await askForLine();
  const field = screen.getByLabelText("Type it in the app");
  expect(field).toHaveProperty("disabled", true);
  await show({ ...GUIDING, steps: [password], phase: "paused" });
  expect(field).toHaveProperty("disabled", true);
  // Sky-Dev plans the next step already.
  await show({ ...GUIDING, steps: [password], phase: "working" });
  expect(field).toHaveProperty("disabled", false);
});

test("a guide that waits for the user to come back can go on where they are", async () => {
  const { called } = core({ mode: "guide" });
  render(<Panel />);
  await ready();
  leave();
  await show({ ...GUIDING, phase: "working", away: true, activity: "You are in another app." });
  expect(screen.getByText("You are in another app.")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "I did it" })).toBeNull();
  press("Go on here");
  expect(called("did_it")).toBe(true);
  comeBack();
  expect(screen.getAllByText("You are in another app.")).toHaveLength(2);
});

test("what was explained just before a step stands with it", async () => {
  core({ mode: "guide" });
  render(<Panel />);
  await ready();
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

test("the card is one line while the user works in their app", async () => {
  core({ mode: "guide" });
  render(<Panel />);
  await ready();
  await show(GUIDING);
  leave();
  expect(screen.queryByText("How do I reply to Ana?")).toBeNull();
  expect(screen.queryByRole("button", { name: "Show again" })).toBeNull();
  expect(screen.getByText("Your turn")).toBeTruthy();
  expect(screen.getByRole("button", { name: "I did it" })).toBeTruthy();
  // Someone who hears the screen gets the whole step all the same.
  const said = "Schicke die Nachricht ab. Click the button “Send”";
  expect(screen.getByText(said).getAttribute("role")).toBe("status");
  // A warning and a question are never hidden.
  await show({ ...GUIDING, warning: "Sky-Dev cannot notice your clicks." });
  expect(screen.getByRole("alert").textContent).toContain("cannot notice");
  const permission = {
    ...{ app: "Terminal", window: "Terminal", risk: "shell" as const },
    reason: "this may run a command on your computer",
    seconds: 30,
    onlyShows: true,
    number: null,
  };
  await show({
    ...GUIDING,
    question: { id: 3, text: "Open Terminal", permission, theirs: null, budget: null },
  });
  expect(asks("Do you want to see how?")?.textContent).toContain("trying to trick you");
  expect(asks("Do you want to see how?")?.textContent).toContain("Next stepOpen Terminal");
  expect(screen.getByRole("button", { name: "Show me" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Do not show it" })).toBeTruthy();

  await show(GUIDING);
  comeBack();
  expect(screen.getByText("How do I reply to Ana?")).toBeTruthy();
});

test("what a finished task has left can be put away for good, or tried again", async () => {
  const { calls, called } = core();
  render(<Panel />);
  await ready();
  const result = { worked: true, text: "It fetches new mail.", seconds: 42 };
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
  await show({ ...answered, wish, result: { worked: false, text: "Stopped.", seconds: 42 } });
  expect(screen.getByText("Stopped.")).toBeTruthy();
  press("Try again");
  await vi.waitFor(() => {
    expect(calls).toContainEqual(["start_task", { text: wish }]);
  });
});

/** The line that offers version 1.2.3, if it is there. */
const offer = () => screen.queryByRole("region", { name: "Update" });

test("offers a newer version in one line", async () => {
  core({ update: "1.2.3" });
  render(<Panel />);
  await ready();
  const notice = within(screen.getByRole("region", { name: "Update" }));
  expect(notice.getByText("Sky-Dev 1.2.3 is ready.")).toBeTruthy();
  expect(notice.getAllByRole("button").map(({ textContent }) => textContent)).toEqual([
    "Update",
    "Later",
  ]);
  // Someone who hears the screen is told about it.
  expect(offer()?.closest("[role=status]")).toBeTruthy();
});

test("offers an update only while it is awake, nothing runs and no other card is there", async () => {
  const { answer } = core({ update: "1.2.3" });
  render(<Panel />);
  await ready();
  expect(offer()).toBeTruthy();
  await hear({ awake: false, state: "off" });
  expect(offer()).toBeNull();
  await hear({});

  const question = { id: 2, text: "Which Ana?", permission: null, theirs: null, budget: null };
  for (const task of [WORKING, { ...WORKING, phase: "paused" }, { ...IDLE, question }] as Task[]) {
    await show(task);
    expect(offer()).toBeNull();
    await show(IDLE);
    expect(offer()).toBeTruthy();
  }
  // What a preview has left stays until the user puts it away.
  const result = { worked: true, text: "That is how it would go.", seconds: 42 };
  await show({ ...IDLE, mode: "preview", phase: "ended", request: "Reply to Ana", result });
  expect(offer()).toBeNull();
  press("Clear");
  expect(offer()).toBeTruthy();

  await hear({ heard: "Open", note: "Say a little more." });
  expect(offer()).toBeNull();
  await hear({ problem: { text: "Sky-Dev found no microphone.", help: "retry" } });
  expect(offer()).toBeNull();
  await hear({});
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
  await ready();
  await askForLine();
  type("What should Sky-Dev do?", "Reply to Ana");
  await enter();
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
  await ready();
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
  await ready();
  await askForLine();
  screen.getByRole("button", { name: "Later" }).focus();
  press("Later");
  expect(called("put_off_update")).toBe(true);
  // The button goes away, so the keyboard is in the line again.
  expect(document.activeElement).toBe(line());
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
  await ready();
  expect(offer()).toBeNull();
  // They choose it in the menu of the icon.
  await act(() => emit("update-asked"));
  expect(await screen.findByText("Sky-Dev 1.2.3 is ready.")).toBeTruthy();
  const result = { worked: true, text: "The mail to Ana is sent.", seconds: 42 };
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
  await show(IDLE);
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
  await ready();
  press("Update");
  expect(await screen.findByText(refusal)).toBeTruthy();
  expect(screen.queryByText("Sky-Dev 1.2.3 is ready.")).toBeNull();
  expect(screen.queryByRole("button", { name: "Update" })).toBeNull();
  press("OK");
  expect(offer()).toBeNull();
  expect(document.activeElement).toBe(screen.getByRole("main"));
});

test("updates from the card, and shows in the same line how far it is", async () => {
  let update: Update = { state: "downloading", version: "1.2.3", percent: null };
  const { calls, called } = core(
    { update: "1.2.3" },
    // It does not return if it works, because the app is closed.
    { install_update: () => new Promise(() => undefined), update_status: () => update },
  );
  const asked = () => calls.filter(([name]) => name === "update_status").length;
  render(<Panel />);
  await ready();
  vi.useFakeTimers();
  await act(() => vi.advanceTimersByTimeAsync(5000));
  // As long as it is only offered, there is nothing to ask.
  expect(asked()).toBe(0);

  screen.getByRole("button", { name: "Update" }).focus();
  press("Update");
  expect(called("install_update")).toBe(true);
  expect(document.activeElement).toBe(screen.getByRole("main"));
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
  await ready();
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
  await ready();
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
  status: null,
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

test("the caption stands under the agent when the bottom is needed", async () => {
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
