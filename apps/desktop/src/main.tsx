import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { StrictMode, type ReactNode } from "react";
import { createRoot } from "react-dom/client";

import { OverlayTest } from "./OverlayTest";
import { SettingsWindow } from "./SettingsWindow";
import "./styles.css";
import { TestWindow } from "./TestWindow";

const { label } = getCurrentWebviewWindow();
const isOverlay = label.startsWith("overlay-");
if (!isOverlay) document.documentElement.classList.add("window");

let page: ReactNode;
if (isOverlay) page = <OverlayTest />;
else if (label === "test-window") page = <TestWindow />;
else page = <SettingsWindow />;

const root = document.getElementById("root");
if (!root) throw new Error("index.html has no #root element");
createRoot(root).render(<StrictMode>{page}</StrictMode>);
