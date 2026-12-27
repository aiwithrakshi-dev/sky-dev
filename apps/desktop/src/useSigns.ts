import { useEffect } from "react";

import { touchCard } from "./ipc";

/** The core hears of it this often at most, in milliseconds. */
const TELL_EVERY_MS = 5000;
/** A mouse that only lies there moves less than this, in pixels. */
const FAR = 4;

/**
 * Tells the core that somebody uses the card: they type, scroll, or move the
 * pointer over it. So the agent does not fall asleep under their hands. A pointer
 * that only lies there says nothing, or it would listen to an empty room.
 */
export function useSigns(awake: boolean) {
  useEffect(() => {
    if (!awake) return;
    let told: ReturnType<typeof setTimeout> | undefined;
    const tell = () => {
      if (told !== undefined) return;
      told = setTimeout(() => {
        told = undefined;
      }, TELL_EVERY_MS);
      void touchCard();
    };

    /** Where the pointer was on the screen when it came, or was last moved. */
    let last: { x: number; y: number } | null = null;
    // The card may come up or grow under a pointer, and that is told as well.
    const move = ({ screenX: x, screenY: y }: PointerEvent) => {
      const isFar = last !== null && Math.hypot(x - last.x, y - last.y) >= FAR;
      if (last === null || isFar) last = { x, y };
      if (isFar) tell();
    };
    const leave = () => {
      last = null;
    };

    const page = document.documentElement;
    page.addEventListener("pointermove", move);
    page.addEventListener("pointerleave", leave);
    // Dictation writes without a key.
    const signs = ["wheel", "keydown", "input"] as const;
    for (const sign of signs) page.addEventListener(sign, tell, { passive: true });
    return () => {
      clearTimeout(told);
      page.removeEventListener("pointermove", move);
      page.removeEventListener("pointerleave", leave);
      for (const sign of signs) page.removeEventListener(sign, tell);
    };
  }, [awake]);
}
