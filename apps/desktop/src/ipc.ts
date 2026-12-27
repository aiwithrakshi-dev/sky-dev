import { invoke } from "@tauri-apps/api/core";

// These types mirror the Rust ones in src-tauri/src and crates/platform.

export interface AppInfo {
  name: string;
  version: string;
  os: string;
  arch: string;
}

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
export type Role = "planner" | "decider";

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
export type Mode = "preview" | "background" | "control";

/** When Sky-Dev asks before a step. */
export type Caution = "always" | "dangerous" | "never";

export interface Preferences {
  /** The user's one permission: see the screen, send it, use mouse and keyboard. */
  allowed: boolean;
  /** The one used last. */
  mode: Mode;
  caution: Caution;
}

/** What the panel shows, mirroring agent/view.rs. */
export interface Task {
  mode: Mode;
  phase: "idle" | "working" | "paused" | "ended";
  /** This pause ends when the user stops using the computer. */
  continuesAlone: boolean;
  request: string;
  activity: string;
  warning: string | null;
  steps: { number: number; description: string; purpose: string; caution: string | null }[];
  question: Question | null;
  result: { worked: boolean; text: string } | null;
}

export interface Question {
  id: number;
  text: string;
  /** Set if it is a request for permission. */
  permission: { reason: string; seconds: number } | null;
}

export interface PanelStatus extends Preferences {
  task: Task;
  /** What to set up first, in words for the user. */
  missing: string | null;
  /** Who gets what Sky-Dev sees. */
  receivers: string[];
}

/** Where a step happens on one display. */
export interface Mark {
  x: number;
  y: number;
  outline: Rect | null;
  text: string;
}

export const getAppInfo = () => invoke<AppInfo>("app_info");
export const getDoctorStatus = () => invoke<DoctorStatus>("doctor_status");
/** Resolves to a message for the user if it did not work. */
export const requestPermission = (permission: Permission) =>
  invoke<string | null>("request_permission", { permission });
export const checkCapture = () => invoke<Report>("check_capture");
export const checkControls = () => invoke<Report>("check_controls");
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
export const setCaution = (caution: Caution) => invoke("set_caution", { caution });
export const tellTask = (text: string) => invoke("tell_task", { text });
/** `null` means no. */
export const answer = async (id: number, text: string | null) => {
  await invoke("answer", { id, text });
};
export const pauseTask = () => invoke("pause_task");
export const continueTask = () => invoke("continue_task");
export const stopTask = () => invoke("stop_task");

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
export const listModels = (provider: ProviderId) =>
  invoke<ModelInfo[]>("list_models", { provider });
export const setRole = (role: Role, provider: ProviderId, model: ModelInfo) =>
  invoke<null>("set_role", { role, provider, model });
export const checkRole = (role: Role) => invoke<string>("check_role", { role });
export const getUsage = () => invoke<UsageSummary>("usage");
