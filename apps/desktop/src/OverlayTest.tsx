import { useEffect } from "react";

import { overlayPainted } from "./ipc";

/** Doctor looks for this square. Keep its colour in step with doctor/overlay.rs. */
export function OverlayTest() {
  useEffect(() => {
    // The first callback runs before the picture is drawn, the second after.
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(() => void overlayPainted());
    });
    return () => {
      cancelAnimationFrame(frame);
    };
  }, []);

  return (
    <div className="flex h-screen items-center justify-center overflow-hidden">
      <div className="relative size-32 bg-[rgb(255,0,200)]">
        <p className="absolute top-full left-1/2 mt-3 -translate-x-1/2 rounded-md bg-black px-3 py-1.5 text-sm whitespace-nowrap text-white">
          Sky-Dev is testing its overlay
        </p>
      </div>
    </div>
  );
}
