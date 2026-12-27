import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useEffect, useState } from "react";

import { overlayPainted, type Mark } from "./ipc";

/** Shows on one display where the agent acts, or would act. */
export function Overlay() {
  const [mark, setMark] = useState<Mark | null>(null);

  useEffect(() => {
    // Only this display's marks: `listen` from the event module hears all.
    const events = getCurrentWebviewWindow().listen<Mark | null>("mark", ({ payload }) => {
      setMark(payload);
    });
    void events.then(overlayPainted);
    return () => {
      void events.then((stop) => {
        stop();
      });
    };
  }, []);

  if (!mark) return null;
  const { x, y, outline, text } = mark;
  // The note stays on the display.
  const flipped = x > window.innerWidth - 340;
  const above = y > window.innerHeight - 120;
  return (
    <div className="relative h-screen overflow-hidden">
      {outline && (
        <div
          className="absolute rounded-sm outline-3 outline-offset-2 outline-teal-500"
          style={{ left: outline.x, top: outline.y, width: outline.width, height: outline.height }}
        />
      )}
      <div
        className="absolute duration-200 ease-out motion-safe:transition-[left,top]"
        style={{ left: x, top: y }}
      >
        <svg width="26" height="30" viewBox="0 0 26 30" aria-hidden="true">
          <path
            d="M2 2 L2 23 L8 18 L12.5 27.5 L16.5 25.5 L12 16.5 L20 16 Z"
            className="fill-teal-600 stroke-white"
            strokeWidth="2"
            strokeLinejoin="round"
          />
        </svg>
        <p
          className={`absolute w-max max-w-xs rounded-md bg-neutral-900 px-3 py-1.5 text-sm wrap-break-word text-white ${flipped ? "right-0" : "left-6"} ${above ? "bottom-9" : "top-7"}`}
        >
          {text}
        </p>
      </div>
    </div>
  );
}
