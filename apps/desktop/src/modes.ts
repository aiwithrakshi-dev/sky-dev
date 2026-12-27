import { Eye, Layers, MousePointer2, Pen, type LucideIcon } from "lucide-react";

import type { Mode } from "./ipc";
import type { Hue } from "./kit";

interface ModeInfo {
  id: Mode;
  name: string;
  description: string;
  icon: LucideIcon;
  /** It has one colour wherever it is. */
  hue: Hue;
  tint: string;
}

export const MODES: ModeInfo[] = [
  {
    id: "control",
    name: "Control",
    description: "Clicks and types by itself. Touch the mouse to pause it.",
    icon: MousePointer2,
    hue: "orange",
    tint: "text-orange-solid",
  },
  {
    id: "guide",
    name: "Guide",
    description: "Shows you how, one step at a time. You click and type yourself.",
    icon: Pen,
    hue: "violet",
    tint: "text-violet-solid",
  },
  {
    id: "background",
    name: "Background",
    description: "Works in one window. Your mouse and keyboard stay yours.",
    icon: Layers,
    hue: "indigo",
    tint: "text-indigo-solid",
  },
  {
    id: "preview",
    name: "Preview",
    description: "Shows each step. Does not click or type.",
    icon: Eye,
    hue: "sky",
    tint: "text-sky-solid",
  },
];

export const modeOf = (mode: Mode) => MODES.find(({ id }) => id === mode);
