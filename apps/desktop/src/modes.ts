import type { Mode } from "./ipc";

export const MODES: { id: Mode; name: string; description: string }[] = [
  {
    id: "control",
    name: "Control",
    description: "Clicks and types by itself. Touch the mouse to pause it.",
  },
  {
    id: "guide",
    name: "Guide",
    description: "Shows you how, one step at a time. You click and type yourself.",
  },
  {
    id: "background",
    name: "Background",
    description: "Works in one window. Your mouse and keyboard stay yours.",
  },
  {
    id: "preview",
    name: "Preview",
    description: "Shows each step. Does not click or type.",
  },
];
