import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { StrictMode, type ReactNode } from "react";
import { createRoot } from "react-dom/client";

import { ClearMarks } from "./ClearMarks";
import { Menu } from "./Menu";
import { Orb } from "./Orb";
import { Overlay } from "./Overlay";
import { OverlayTest } from "./OverlayTest";
import { Panel } from "./Panel";
import { SettingsWindow } from "./SettingsWindow";
import "./styles.css";
import { TestWindow } from "./TestWindow";

const { label } = getCurrentWebviewWindow();
const isOverlay = label.startsWith("overlay-");
const isMarksButton = label.startsWith("marks-");
// These float on the desktop, so their windows have no background.
if (label === "panel" || label === "orb" || label === "menu" || isMarksButton)
  document.documentElement.classList.add("floating");
else if (!isOverlay) document.documentElement.classList.add("window");

let page: ReactNode;
if (label.startsWith("overlay-test-")) page = <OverlayTest />;
else if (isOverlay) page = <Overlay />;
else if (isMarksButton) page = <ClearMarks isLeft={label.startsWith("marks-left-")} />;
else if (label === "menu") page = <Menu />;
else if (label === "orb") page = <Orb />;
else if (label === "panel") page = <Panel />;
else if (label === "test-window") page = <TestWindow />;
else page = <SettingsWindow />;

const root = document.getElementById("root");
if (!root) throw new Error("index.html has no #root element");
createRoot(root).render(<StrictMode>{page}</StrictMode>);
