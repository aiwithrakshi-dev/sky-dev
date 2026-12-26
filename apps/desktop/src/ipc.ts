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

export type ProviderId = "anthropic" | "openAi" | "openRouter" | "compatible";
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
  providers: { id: ProviderId; name: string; hasKey: boolean }[];
  roles: Partial<Record<Role, Choice>>;
  serverAddress: string | null;
  /** What turns speech into text on this computer. It goes before the Transcriber. */
  speechHere: SpeechChoice;
}

export interface SpeechChoice {
  /** The speech model in use. `null` leaves it to the Transcriber of a provider. */
  model: string | null;
  /** What the user speaks. `null` if the model has to find it out each time. */
  language: string | null;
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
  languages: { code: string; name: string }[];
}

export interface Totals {
  requests: number;
  inputTokens: number;
  outputTokens: number;
  nanodollars: number;
  unpricedRequests: number;
}

export interface UsageSummary {
  today: Totals;
  tasks: ({ task: string } & Totals)[];
  pricesFrom: string;
}

/** What Sky-Dev may do during a task. */
export type Mode = "preview" | "guide" | "background" | "control";

/** When Sky-Dev asks before a step. */
export type Caution = "always" | "dangerous" | "never";

export interface Preferences extends Choices {
  /** The user's one permission: see the screen, send it, use mouse and keyboard. */
  allowed: boolean;
  /** Sky-Dev may listen, and send what is said to the chosen provider. */
  hears: boolean;
  /** The one used last. */
  mode: Mode;
  caution: Caution;
}

export type Pace = "careful" | "normal" | "fast";

/** An app as the system knows it, and as people do. */
export interface KnownApp {
  id: string;
  name: string;
}

/** What the user can set, mirroring preferences.rs. */
export interface Choices {
  /** What the user always wants, in their own words. Every task gets it. */
  instructions: string;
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
  keepsHistory: boolean;
  /** Keeps the pictures of each task on this computer, for finding mistakes. */
  keepsPictures: boolean;
  /** For a day. `null` without a limit. */
  budgetCents: number | null;
  /** Asks GitHub once a day whether there is a newer version. */
  looksForUpdates: boolean;
}

/** One finished task, mirroring crates/store. */
export interface PastTask {
  id: number;
  /** When it began, in seconds since 1970. */
  at: number;
  request: string;
  mode: Mode;
  steps: string[];
  /** `null` if Sky-Dev was closed in the middle of it. */
  worked: boolean | null;
  outcome: string;
  cost: Totals;
}

/** Whether Sky-Dev listens, mirroring voice/mod.rs. */
export interface Voice {
  state: "off" | "starting" | "listening" | "hearing" | "understanding";
  /** The talk shortcut is held down. */
  held: boolean;
  /** Sky-Dev is saying something aloud. */
  speaking: boolean;
  /** What was understood, when Sky-Dev did not simply do it. */
  heard: string | null;
  /** What Sky-Dev made of it. */
  note: string | null;
  /** Why Sky-Dev does not listen, and what would help. */
  problem: { text: string; help: "retry" | "agree" | "settings" | "microphone" } | null;
}

/** How the user talks to Sky-Dev, for the settings. */
export interface VoiceStatus {
  /** The talk shortcut as the core reads it. */
  shortcut: string;
  /** The same keys as they are printed on a keyboard. */
  shortcutName: string;
  /**
   * This system names a key by what the keyboard layout prints on it (Windows),
   * and not by where it is (a Mac).
   */
  keysByLabel: boolean;
  onOpen: boolean;
  whileWorking: boolean;
  /** Answers to what was asked aloud are said aloud. */
  speaks: boolean;
  /** Why the talk shortcut does not work, if it does not. */
  shortcutProblem: string | null;
}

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
  result: { worked: boolean; text: string } | null;
  /** There is something on the screen that the user can clear. */
  marks: boolean;
  /** The bar is near the bottom of the display, so its cards are above it. */
  below: boolean;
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

/** What there is to do at a step. */
export type Deed =
  "click" | "doubleClick" | "rightClick" | "drag" | "scroll" | "type" | "press" | "open";

export interface Question {
  id: number;
  text: string;
  /** Set if it is a request for permission. */
  permission: {
    reason: string;
    seconds: number;
    /** Nothing happens after a yes. The user is only shown how to do it. */
    onlyShows: boolean;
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
  task: Task;
  /** What to set up first, in words for the user. */
  missing: string | null;
  /** Who gets what Sky-Dev sees. */
  receivers: string[];
  /** Which provider gets what the user says, if it is one. */
  speech: string | null;
  /** This computer turns speech into text, so nobody gets it. */
  speechHere: boolean;
  voice: Voice;
  /** The keys that are held down to talk, as they are printed on a keyboard. */
  shortcut: string;
  /** The newer version that the bar offers, if there is one. */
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
  /** What nothing should be written over, such as the bar. */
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
export const openSettings = () => invoke("open_settings");
export const hidePanel = () => invoke("hide_panel");
export const fitPanel = (height: number) => invoke("fit_panel", { height });
export const getPanelStatus = () => invoke<PanelStatus>("panel_status");
export const agree = () => invoke("agree");
export const startTask = (text: string, mode: Mode) => invoke("start_task", { text, mode });
export const getPreferences = () => invoke<Preferences>("preferences");
export const allowControl = (allowed: boolean) => invoke("allow_control", { allowed });
export const allowMicrophone = (allowed: boolean) => invoke("allow_microphone", { allowed });
/** A task that is spoken works the way the bar is set. */
export const saveMode = (mode: Mode) => invoke("set_mode", { mode });
export const setCaution = (caution: Caution) => invoke("set_caution", { caution });
export const tellTask = (text: string) => invoke("tell_task", { text });
/** "noSecret" says that a question is about no password, so that it can be answered. */
export const answer = (id: number, button: "no" | "yes" | "done" | "noSecret") =>
  invoke("answer", { id, button });
export const pauseTask = () => invoke("pause_task");
export const continueTask = () => invoke("continue_task");
export const stopTask = () => invoke("stop_task");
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
export const startsAtLogin = () => invoke<boolean>("starts_at_login");
export const setStartsAtLogin = (starts: boolean) => invoke("set_starts_at_login", { starts });

export const getUpdate = () => invoke<Update>("update_status");
/** Rejects with a message for the user, and so does the next one. */
export const checkForUpdate = () => invoke<Update>("check_for_update");
/** Downloads it, installs it and opens the new version. Only ends if that fails. */
export const installUpdate = () => invoke<null>("install_update");
/** The bar does not offer this version again for a day. */
export const putOffUpdate = () => invoke<null>("put_off_update");

export const startListening = () => invoke("listen");
/** Also puts away what the bar said about listening. */
export const stopListening = () => invoke("stop_listening");
/** Ends what Sky-Dev is saying aloud. */
export const stopSpeaking = () => invoke("stop_speaking");
export const getVoiceStatus = () => invoke<VoiceStatus>("voice_status");
export const setVoiceOptions = (options: Pick<VoiceStatus, "onOpen" | "whileWorking" | "speaks">) =>
  invoke("set_voice_options", options);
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
export const setSpeechLanguage = (language: string | null) =>
  invoke<null>("set_speech_language", { language });
export const testSpeechModel = () => invoke<string>("test_speech_model");
export const getUsage = () => invoke<UsageSummary>("usage");
