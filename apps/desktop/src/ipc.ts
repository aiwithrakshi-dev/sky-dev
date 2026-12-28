import { invoke } from "@tauri-apps/api/core";

// These types mirror the Rust ones in src-tauri/src and crates/platform.

export interface AppInfo {
  name: string;
  version: string;
  os: string;
  arch: string;
}

/** What is known about a newer version, mirroring update.rs. */
export type Update =
  /** This copy cannot update itself. */
  | { state: "off" }
  /** Nothing newer is known. It last looked then, in seconds since 1970. */
  | { state: "none"; checked: number | null; refused: boolean }
  | { state: "checking" }
  /** The notes say what is new. They may be empty. */
  | { state: "ready"; version: string; notes: string }
  /** `null` if nobody knows how large it is. */
  | { state: "downloading"; version: string; percent: number | null }
  | { state: "installing"; version: string };

export type Permission = "screenRecording" | "accessibility" | "microphone" | "inputMonitoring";

export interface PermissionStatus {
  permission: Permission;
  access: "granted" | "denied" | "notAsked";
  required: boolean;
}

export interface DoctorStatus {
  permissions: PermissionStatus[];
  blockedWindows: string[];
}

export interface Report {
  passed: boolean;
  summary: string;
  items: { label: string; detail: string; passed: boolean }[];
  pictures: { label: string; source: string }[];
}

export interface Point {
  x: number;
  y: number;
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface TestPage {
  button: Rect;
  field: Rect;
  slider: Rect;
  list: Rect;
  /** The page has the keyboard. */
  focused: boolean;
  clicks: number;
  doubleClicks: number;
  text: string;
  sliderValue: number;
  scrolled: number;
}

export type ProviderId = "anthropic" | "openAi" | "openRouter" | "elevenLabs" | "compatible";
export type Role = "planner" | "decider" | "transcriber";

/** Dollars for a million tokens. */
export interface Price {
  input: number;
  output: number;
  cachedInput: number;
  cacheWrite: number;
}

/** `null` means the provider does not say. */
export interface ModelInfo {
  id: string;
  name: string;
  vision: boolean | null;
  tools: boolean | null;
  audio: boolean | null;
  price: Price | null;
}

export interface Choice {
  provider: ProviderId;
  model: ModelInfo;
  tested: boolean;
}

export interface ModelsStatus {
  providers: {
    id: ProviderId;
    name: string;
    hasKey: boolean;
    /** When it has answered last, in seconds since 1970, and how fast. */
    tested: { at: number; ms: number } | null;
  }[];
  roles: Partial<Record<Role, Choice>>;
  serverAddress: string | null;
  /** What turns speech into text on this computer. It goes before the Transcriber. */
  speechHere: SpeechChoice;
}

export interface SpeechChoice {
  /** The speech model in use. `null` leaves it to the Transcriber of a provider. */
  model: string | null;
}

/** A model that turns speech into text on this computer. */
export interface SpeechModel {
  id: string;
  name: string;
  about: string;
  bytes: number;
  downloaded: boolean;
  /** How many of the bytes have arrived, while it is being downloaded. */
  received: number | null;
  /** How many are there of a download that was not completed. */
  kept: number;
}

export interface SpeechHere extends SpeechChoice {
  /** Why this computer cannot do it, if it cannot. */
  problem: string | null;
  models: SpeechModel[];
}

export interface Totals {
  requests: number;
  inputTokens: number;
  outputTokens: number;
  nanodollars: number;
  unpricedRequests: number;
}

export interface Day {
  /** Of the week, from 0 for Sunday on. */
  weekday: number;
  nanodollars: number;
}

export interface UsageSummary {
  today: Totals;
  tasks: ({ task: string } & Totals)[];
  /** The last seven days, today included. */
  week: Totals;
  /** How many different things it has cost something for in that time. */
  tasksThisWeek: number;
  byProvider: ({ provider: string; tasks: number } & Totals)[];
  /** Seven of them, the oldest first. */
  days: Day[];
  pricesFrom: string;
}

/** What Sky-Dev may do during a task. */
export type Mode = "preview" | "guide" | "background" | "control";

/** The one language in which Sky-Dev listens, answers and speaks. */
export type Language = "english" | "hindi" | "kannada";

/** When Sky-Dev asks before a step. */
export type Caution = "essentials" | "dangerous" | "always" | "never";

export interface Preferences extends Choices {
  /** The user's one permission: see the screen, send it, use mouse and keyboard. */
  allowed: boolean;
  /** Sky-Dev may listen, and send what is said to the chosen provider. */
  hears: boolean;
  /** What Sky-Dev does with a task. Every new one works this way. */
  mode: Mode;
  caution: Caution;
  asks: Asks;
}

/** What it asks about besides the essentials. Mirrors gate.rs. */
export interface Asks {
  send: boolean;
  delete: boolean;
  close: boolean;
  shell: boolean;
}

export type Pace = "careful" | "normal" | "fast";

/** An app as the system knows it, and as people do. */
export interface KnownApp {
  id: string;
  name: string;
}

/** How light the windows are. */
export type Appearance = "system" | "dark" | "light";
/** Where the agent is while it talks with the user. */
export type Place = "middle" | "right" | "left";
export type SpeechSpeed = "slow" | "normal" | "fast";

/** What Sky-Dev always does in one app. */
export interface AppNote {
  app: string;
  note: string;
}

/** What the user can set, mirroring preferences.rs. */
export interface Choices {
  language: Language;
  /** What the user always wants, in their own words. Every task gets it. */
  instructions: string;
  /** They count. Otherwise they are only kept. */
  followsInstructions: boolean;
  /** The same, but only for one app each. */
  appNotes: AppNote[];
  pace: Pace;
  /** A task ends after this many steps, or this many minutes. */
  mostSteps: number;
  mostMinutes: number;
  /** The longer side of the pictures that a model gets, in pixels. */
  pictureSize: number;
  /** Sky-Dev never sees these. Password managers are always left out as well. */
  hiddenApps: KnownApp[];
  /** Private mode: Sky-Dev sees nothing but this app. */
  onlyApp: KnownApp | null;
  /** The app of the private mode, also while that is off. */
  lastOnlyApp: KnownApp | null;
  keepsHistory: boolean;
  /** Older tasks go by themselves. `null` keeps them all. */
  historyDays: number | null;
  /** Learns from talks and tasks, and uses what it has learned. */
  learns: boolean;
  /** Keeps the pictures of each task on this computer, for finding mistakes. */
  keepsPictures: boolean;
  /** For a day. `null` without a limit. */
  budgetCents: number | null;
  /** Asks GitHub once a day whether there is a newer version. */
  looksForUpdates: boolean;
  appearance: Appearance;
  place: Place;
  /** The kingfisher flies in the card while it works. */
  showsBird: boolean;
  /** The card stays after a task until the user puts it away. */
  keepsCard: boolean;
  speechSpeed: SpeechSpeed;
  /** The microphone that it listens through. `null` for the one of the system. */
  microphone: string | null;
}

/** Something that Sky-Dev has learned for good, mirroring crates/store. */
export interface Lesson {
  id: number;
  /** When it was learned, in seconds since 1970. */
  at: number;
  /** How something is done. Otherwise it is about the user. */
  isWay: boolean;
  text: string;
}

/** One finished task, mirroring crates/store. */
export interface PastTask {
  id: number;
  /** When it began, in seconds since 1970. */
  at: number;
  request: string;
  /** "talk" if there was nothing to do, only something to say. */
  mode: Mode | "talk";
  steps: string[];
  /** `null` if Sky-Dev was closed in the middle of it. */
  worked: boolean | null;
  outcome: string;
  /** How long it took. `null` if nobody knows. */
  seconds: number | null;
  cost: Totals;
}

/** Whether Sky-Dev listens and speaks, mirroring voice/mod.rs. */
export interface Voice {
  /** The agent is open. */
  awake: boolean;
  state: "off" | "starting" | "listening" | "hearing" | "understanding";
  /** Asleep, it can hear its name right now. */
  hearsName: boolean;
  /** The talk shortcut is held down. */
  held: boolean;
  /** Sky-Dev is saying something aloud. */
  speaking: boolean;
  /** It works out what to answer. */
  thinking: boolean;
  /** The computer is locked, so nobody can read anything. */
  locked: boolean;
  /** What the user said last. */
  heard: string | null;
  /** What Sky-Dev answers, also if it is not said aloud. */
  said: string | null;
  /** A hint about listening. */
  note: string | null;
  /** Why Sky-Dev does not listen, and what would help. */
  problem: {
    text: string;
    help: "retry" | "agree" | "settings" | "voice" | "name" | "microphone";
  } | null;
}

/** What the agent shows, mirroring orb.rs. */
export interface OrbStatus {
  /** What it is called: "Jarvis" for "Hey Jarvis", and "Sky-Dev" without a name. */
  name: string;
  big: boolean;
  voice: Voice;
  task: Task;
}

/** What the user can switch about talking to Sky-Dev. */
export interface VoiceOptions {
  /** It opens when it hears its name. */
  hearsName: boolean;
  whileWorking: boolean;
  /** Answers are said aloud. */
  speaks: boolean;
  /** It is quiet and listens as soon as the user talks while it speaks. */
  talksOver: boolean;
  /** The agent stays in the corner while it sleeps. */
  showsAsleep: boolean;
}

/** How easily it hears its name: only when it is said clearly, or also when it is not. */
export type Ear = "strict" | "normal" | "keen";

/** How the user talks to Sky-Dev, for the settings. */
export interface VoiceStatus extends VoiceOptions {
  ear: Ear;
  /** The talk shortcut as the core reads it. */
  shortcut: string;
  /** The same keys as they are printed on a keyboard. */
  shortcutName: string;
  /**
   * This system names a key by what the keyboard layout prints on it (Windows),
   * and not by where it is (a Mac).
   */
  keysByLabel: boolean;
  /** Why the talk shortcut does not work, if it does not. */
  shortcutProblem: string | null;
  /** The name that it wakes to, as it was typed. Empty if there is none yet. */
  name: string;
  /** What it is called: "Jarvis" for "Hey Jarvis", and "Sky-Dev" without a name. */
  shortName: string;
  /** What to say to open it: "Hey Jarvis" for "Jarvis". Empty without a name. */
  call: string;
  /** Why it cannot hear its name although it should. */
  nameProblem: string | null;
  /** There is a key of ElevenLabs. */
  hasKey: boolean;
  /** It has learned how the user sounds, and whether only that voice counts. */
  knowsMe: boolean;
  onlyMe: boolean;
  /** The voice of ElevenLabs that speaks. `null` for the voice of the computer. */
  voice: { id: string; name: string } | null;
  /** Who turns speech into text, or what is missing for that. */
  hearing: { by: string | null; problem: string | null };
}

/** A voice in the user's account at ElevenLabs. */
export interface VoiceInfo {
  id: string;
  name: string;
  /** Such as "Warm, Indian, female". */
  about: string;
}

/** The pages of the settings that other windows can open. */
export type SettingsPage = "Voice" | "Name & voice" | "Providers & models" | "Modes & safety";

/** What the panel shows, mirroring agent/view.rs. */
export interface Task {
  mode: Mode;
  /** In "yourTurn", a guide waits for the user to do the last step. */
  phase: "idle" | "working" | "yourTurn" | "paused" | "ended";
  /** This pause ends when the user stops using the computer. */
  continuesAlone: boolean;
  /**
   * The user is in another app. A guide waits until they are back, or until they
   * say that it goes on there.
   */
  away: boolean;
  request: string;
  /** The same, with everything that the user has said about it since. */
  wish: string;
  activity: string;
  warning: string | null;
  steps: Step[];
  question: Question | null;
  /**
   * The question is about a single step that was said, and its time stands still.
   * A task is paused then.
   */
  questionWaits: boolean;
  result: { worked: boolean; text: string; seconds: number } | null;
  /** What it has used until now. */
  used: Totals;
  /** They have talked about something else since it ended. */
  isPast: boolean;
  /** There is something on the screen that the user can clear. */
  marks: boolean;
}

export interface Step {
  number: number;
  /** Exactly what to do, in Sky-Dev's own words. */
  description: string;
  /** What the model says about it, in the user's language. */
  purpose: string;
  caution: string | null;
  /** `null` for something that is only explained. */
  deed: Deed | null;
  /** It is about a password or a code, which goes into the app and never in here. */
  theirs: boolean;
}

/** Mirrors gate.rs. */
export type Risk =
  | "send"
  | "delete"
  | "erase"
  | "notAsked"
  | "pay"
  | "credentials"
  | "close"
  | "powerOff"
  | "systemSettings"
  | "someSetting"
  | "protection"
  | "terminal"
  | "shell"
  | "overwrite"
  | "unclear"
  | "unchecked";

/** What there is to do at a step. */
export type Deed =
  "click" | "doubleClick" | "rightClick" | "drag" | "scroll" | "type" | "press" | "open";

export interface Question {
  id: number;
  text: string;
  /** Set if it is a request for permission. */
  permission: {
    /** Where it would happen. Both may be empty. */
    app: string;
    window: string;
    /** What kind of risk it is, if it is one. */
    risk: Risk | null;
    reason: string;
    seconds: number;
    /** Nothing happens after a yes. The user is only shown how to do it. */
    onlyShows: boolean;
    /**
     * Such as "4 7". Somebody who says yes and this number has seen the question.
     * `null` if only a button allows it.
     */
    number: string | null;
  } | null;
  /**
   * It is about a password or a code. The user enters it in the app that wants
   * it, and only says that they have. "Perhaps" it only mentions one, and a yes
   * or a no is an answer.
   */
  theirs: "surely" | "perhaps" | null;
  /**
   * Set if the money for today is used up, in words such as "$2.00". The task
   * waits until the user says whether it goes on.
   */
  budget: { limit: string; spent: string } | null;
}

export interface PanelStatus extends Preferences {
  /** What it is called: "Jarvis" for "Hey Jarvis", and "Sky-Dev" without a name. */
  name: string;
  task: Task;
  /** What to set up first, in words for the user. */
  missing: string | null;
  /** Who gets what Sky-Dev sees. */
  receivers: string[];
  /** Whose model plans the steps. */
  planner: string | null;
  /** Which provider gets what the user says, if it is one. */
  speech: string | null;
  /** This computer turns speech into text, so nobody gets it. */
  speechHere: boolean;
  /** Which provider gets the text of what Sky-Dev says aloud, if it is one. */
  voiceBy: string | null;
  voice: Voice;
  /** The keys that are held down to talk, as they are printed on a keyboard. */
  shortcut: string;
  /** The newer version that the card offers, if there is one. */
  update: string | null;
}

/** Everything Sky-Dev draws on one display, in the units of its page. */
export interface Drawing {
  /** Sky-Dev's own pointer. */
  pointer: Point | null;
  marks: Mark[];
  /** What is said about no place in particular. */
  caption: Note | null;
  /** At the bottom it would be in the way. */
  captionOnTop: boolean;
  /** It belongs beside this instead: a window that lies over everything drawn. */
  beside: Rect | null;
  /** What Sky-Dev is doing, at the bottom of the screen. */
  status: { mode: Mode; paused: boolean } | null;
  /** What nothing should be written over, such as the agent. */
  avoid: Rect[];
}

export interface Mark {
  /** The same for as long as the mark is there. */
  id: number;
  shape: "highlight" | "circle" | "arrow" | "note";
  /** What it is about. */
  area: Rect;
  /** Where something is dragged from. */
  from: Point | null;
  note: Note | null;
}

export interface Note {
  /** Of a step. */
  number: number | null;
  deed: Deed | null;
  /** What the model says about it, in the user's language. */
  text: string | null;
  /** Exactly what to do, in Sky-Dev's own words. */
  exact: string | null;
  caution: string | null;
}

export const getAppInfo = () => invoke<AppInfo>("app_info");
export const getDoctorStatus = () => invoke<DoctorStatus>("doctor_status");
/** Resolves to a message for the user if it did not work. */
export const requestPermission = (permission: Permission) =>
  invoke<string | null>("request_permission", { permission });
export const checkCapture = () => invoke<Report>("check_capture");
export const checkControls = () => invoke<Report>("check_controls");
/** Listens for a few seconds. Nothing is recorded or sent. */
export const checkMicrophone = () => invoke<Report>("check_microphone");
/** Says one sentence with the system's voice. Nothing is sent anywhere. */
export const checkSpeech = () => invoke<Report>("check_speech");
export const checkOverlay = () => invoke<Report>("check_overlay");
export const checkShortcut = (shortcut: string) => invoke<Report>("check_shortcut", { shortcut });
/** Waits until the user presses Esc twice. */
export const checkStop = () => invoke<Report>("check_stop");
export const testPageChanged = (page: TestPage) => invoke("test_page_changed", { page });
export const overlayPainted = () => invoke("overlay_painted");

export const openPanel = () => invoke("open_panel");
/** `null` opens them where they were. */
export const openSettings = (page: SettingsPage | null) => invoke("open_settings", { page });

/** `still` says that the user wants nothing to move by itself, which only a page knows. */
export const getOrbStatus = () =>
  invoke<OrbStatus>("orb_status", {
    still: window.matchMedia("(prefers-reduced-motion: reduce)").matches,
  });
/** Does the one thing that makes sense at that moment. */
export const clickOrb = () => invoke("click_orb");
/** A menu of the system: Type, Stop, Settings, Close. */
export const openOrbMenu = () => invoke("open_orb_menu");
/** Sends the agent to sleep. A task goes on. */
export const closeAgent = () => invoke("close_agent");
/** There is nothing to type into any more, so the keyboard goes back to the app. */
export const leaveLine = () => invoke("leave_line");
/** Somebody uses the card, so the agent stays awake. */
export const touchCard = () => invoke("touch_card");
/** The card is this high. 0 puts it away. */
/** Later than every one before it, also after the page was loaded again. */
let turn = Date.now();
export const fitPanel = (height: number) => invoke("fit_panel", { height, turn: ++turn });
export const getPanelStatus = () => invoke<PanelStatus>("panel_status");
export const agree = () => invoke("agree");
/** It works the way that is saved. */
export const startTask = (text: string) => invoke("start_task", { text });
export const getPreferences = () => invoke<Preferences>("preferences");
export const allowControl = (allowed: boolean) => invoke("allow_control", { allowed });
export const allowMicrophone = (allowed: boolean) => invoke("allow_microphone", { allowed });
export const saveMode = (mode: Mode) => invoke("set_mode", { mode });
export const setAsks = (asks: Asks) => invoke("set_asks", { asks });
export const setCaution = (caution: Caution) => invoke("set_caution", { caution });
export const tellTask = (text: string) => invoke("tell_task", { text });
/** "noSecret" says that a question is about no password, so that it can be answered. */
export const answer = (id: number, button: "no" | "yes" | "done" | "noSecret") =>
  invoke("answer", { id, button });
/** While somebody types what to change. */
export const pauseTask = () => invoke("pause_task");
/** The user has done the step of a guide, or wants it to go on where they are. */
export const didIt = () => invoke("did_it");
/** Draws the step of a guide once more, and says it aloud. */
export const showAgain = () => invoke("show_again");
/** Has the step explained in another way. */
export const needHelp = () => invoke("need_help");
/** The same request once more, for Sky-Dev to do. */
export const doItForMe = () => invoke("do_it_for_me");
/** Takes everything off the screen that Sky-Dev has drawn. */
export const clearMarks = () => invoke("clear_marks");

/** Resolves to what was saved: a number out of range is moved into it. */
export const saveChoices = (choices: Choices) => invoke<Choices>("save_choices", { choices });
/** The apps that have a window open right now, by name. */
export const getOpenApps = () => invoke<KnownApp[]>("open_apps");
/** The newest first. */
export const getHistory = () => invoke<PastTask[]>("history");
/** Takes every task, and every picture that was kept, off this computer. */
export const wipeHistory = () => invoke("wipe_history");
/** Opens the folder with the pictures that were kept. */
export const openPictures = () => invoke("open_pictures");
export const getLessons = () => invoke<Lesson[]>("lessons");
export const forgetLesson = (id: number) => invoke("forget_lesson", { id });
export const forgetEverything = () => invoke("forget_everything");
export const startsAtLogin = () => invoke<boolean>("starts_at_login");
export const setStartsAtLogin = (starts: boolean) => invoke("set_starts_at_login", { starts });

export const getUpdate = () => invoke<Update>("update_status");
/** Rejects with a message for the user, and so does the next one. */
export const checkForUpdate = () => invoke<Update>("check_for_update");
/** Downloads it, installs it and opens the new version. Only ends if that fails. */
export const installUpdate = () => invoke<null>("install_update");
/** The card does not offer this version again for a day. */
export const putOffUpdate = () => invoke<null>("put_off_update");

/** Tries once more to listen. */
export const startListening = () => invoke("listen");
export const getVoiceStatus = () => invoke<VoiceStatus>("voice_status");
export const setVoiceOptions = (options: VoiceOptions) =>
  invoke("set_voice_options", { ...options });
/** Resolves to a message. Rejects with what to change if the name is no good. */
export const saveName = (name: string) => invoke<string>("save_name", { name });
/** Listens to one of three sentences, from 0. Resolves to whether that was the last one. */
export const teachVoice = (sentence: number) => invoke<boolean>("teach_voice", { sentence });
/** How many sentences were not acted on today, and why. */
export interface LeftOut {
  somebodyElse: number;
  itsOwnVoice: number;
  noSpeech: number;
  onlyThanks: number;
  tooLate: number;
}

export const leftOutToday = () => invoke<LeftOut>("left_out_today");

export const setOnlyMe = (onlyMe: boolean) => invoke<null>("set_only_me", { onlyMe });
export const forgetMyVoice = () => invoke<null>("forget_my_voice");
export const setEar = (ear: Ear) => invoke<null>("set_ear", { ear });
/** Waits up to 10 seconds for the name. Rejects with a sentence if it did not come. */
export const tryName = () => invoke<string>("try_name");
export const listVoices = () => invoke<VoiceInfo[]>("list_voices");
/** Says a sentence with this voice, and keeps it if that worked. */
export const saveVoice = (id: string) => invoke<string>("save_voice", { id });
/** The voice of the computer speaks again. */
export const forgetVoice = () => invoke<null>("forget_voice");
/** Rejects with a message for the user if the keys cannot be used. */
export const setTalkShortcut = (shortcut: string) => invoke("set_talk_shortcut", { shortcut });
/** While the settings wait for new keys, the old ones must not start listening. */
export const holdTalkShortcut = (held: boolean) => invoke("hold_talk_shortcut", { held });

// These reject with a message for the user. None of them returns a key.
export const getModelsStatus = () => invoke<ModelsStatus>("models_status");
/** Rust reads the key from the clipboard, so it never reaches this page. */
export const pasteKey = (provider: ProviderId) => invoke<string>("paste_key", { provider });
export const removeKey = (provider: ProviderId) => invoke<null>("remove_key", { provider });
export const openKeyPage = (provider: ProviderId) => invoke<null>("open_key_page", { provider });
export const setServerAddress = (address: string) =>
  invoke<string>("set_server_address", { address });
export const testConnection = (provider: ProviderId) =>
  invoke<string>("test_connection", { provider });
/** For a Transcriber, only the models that turn speech into text. */
export const listModels = (provider: ProviderId, role: Role) =>
  invoke<ModelInfo[]>("list_models", { provider, role });
export const setRole = (role: Role, provider: ProviderId, model: ModelInfo) =>
  invoke<null>("set_role", { role, provider, model });
export const checkRole = (role: Role) => invoke<string>("check_role", { role });

/** What this computer can do to turn speech into text by itself. */
export const getSpeechHere = () => invoke<SpeechHere>("speech_here");
/** Resolves when the model is there and in use, or when the user cancelled. */
export const downloadSpeechModel = (model: string) =>
  invoke<string>("download_speech_model", { model });
export const cancelSpeechDownload = () => invoke<null>("cancel_speech_download");
export const deleteSpeechModel = (model: string) => invoke<null>("remove_speech_model", { model });
/** `null` leaves it to the Transcriber of a provider. */
export const chooseSpeechModel = (model: string | null) =>
  invoke<null>("use_speech_model", { model });
export const testSpeechModel = () => invoke<string>("test_speech_model");
export const getUsage = () => invoke<UsageSummary>("usage");

/** What the menu of the icon next to the clock shows, mirroring menu.rs. */
export interface MenuStatus {
  name: string;
  mode: Mode;
  allowed: boolean;
  shortcut: string;
  /** The app of the private mode, also while that is off. */
  privateApp: string | null;
  isPrivate: boolean;
  /** The agent is open. */
  awake: boolean;
  running: boolean;
  paused: boolean;
  marks: boolean;
  /** `limit` is `null` without a budget, and `part` is how much of it is used, up to 1. */
  today: { spent: string; limit: string | null; part: number };
  /** A newer version, if there is one. */
  update: string | null;
}
export type MenuItem =
  | "open"
  | "type"
  | "pause"
  | "goOn"
  | "stop"
  | "clear"
  | "update"
  | "settings"
  | "sleep"
  | "quit"
  | "nothing";
export const getMenuStatus = () => invoke<MenuStatus>("menu_status");
/** Closes the menu, and does it. */
export const chooseInMenu = (item: MenuItem) => invoke("choose_in_menu", { item });
/** Without an app that it was for before, the settings open. */
export const setPrivate = (isPrivate: boolean) => invoke("set_private", { isPrivate });
export const fitMenu = (height: number) => invoke("fit_menu", { height });

/** The names of the microphones of this computer. */
export const getMicrophones = () => invoke<string[]>("microphones");
/** Listens for a few seconds and tells how loud it is, as "microphone-level". */
export const hearLevel = () => invoke("hear_level");
/** Saves a table in the folder for downloads. Resolves to where it is. */
export const exportHistory = () => invoke<string>("export_history");
export const exportUsage = () => invoke<string>("export_usage");
export const isWelcomed = () => invoke<boolean>("is_welcomed");
/** The first steps are done, or the user does not want them. */
export const setWelcomed = () => invoke("set_welcomed");
