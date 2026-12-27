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

export const getAppInfo = () => invoke<AppInfo>("app_info");
export const getDoctorStatus = () => invoke<DoctorStatus>("doctor_status");
/** Resolves to a message for the user if it did not work. */
export const requestPermission = (permission: Permission) =>
  invoke<string | null>("request_permission", { permission });
export const checkCapture = () => invoke<Report>("check_capture");
export const checkControls = () => invoke<Report>("check_controls");
export const checkOverlay = () => invoke<Report>("check_overlay");
export const checkShortcut = (shortcut: string) => invoke<Report>("check_shortcut", { shortcut });
export const testPageChanged = (page: TestPage) => invoke("test_page_changed", { page });
export const overlayPainted = () => invoke("overlay_painted");
