import { CircleCheck } from "lucide-react";
import { createContext, use, useCallback, useEffect, useState } from "react";
import { createPortal } from "react-dom";

import { bad, good } from "./ui";

interface Outcome {
  worked: boolean;
  message: string;
}

/** Runs one thing at a time and keeps what to tell the user about it. */
export function useAction() {
  const [busy, setBusy] = useState(false);
  const [outcome, setOutcome] = useState<Outcome | null>(null);

  /** The core rejects with a message for the user. Returns whether it worked. */
  const run = useCallback(async (action: () => Promise<string | null>) => {
    setBusy(true);
    setOutcome(null);
    try {
      const message = await action();
      if (message) setOutcome({ worked: true, message });
      return true;
    } catch (error) {
      const message =
        typeof error === "string"
          ? error
          : "Something went wrong. Quit Sky-Dev from its icon next to the clock, then try again.";
      setOutcome({ worked: false, message });
      return false;
    } finally {
      setBusy(false);
    }
  }, []);

  /** What was said about the last thing is over. */
  const clear = useCallback(() => {
    setOutcome(null);
  }, []);

  return { busy, outcome, run, clear };
}

/** Where the settings show what has worked. Without it, that stands where it was done. */
export const Toasts = createContext<HTMLElement | null>(null);

/** Always present, so that screen readers announce changes. */
export function OutcomeText({ outcome }: { outcome: Outcome | null }) {
  const toasts = use(Toasts);
  const isElsewhere = toasts !== null && outcome?.worked === true;
  return (
    <div role="status" className="text-sm">
      {isElsewhere && createPortal(<Toast outcome={outcome} />, toasts)}
      {outcome && !isElsewhere && (
        <p className={`mt-3 ${outcome.worked ? good : bad}`}>{outcome.message}</p>
      )}
    </div>
  );
}

/** It goes by itself once there was time to read it, but not from under the pointer. */
function Toast({ outcome }: { outcome: Outcome }) {
  const [gone, setGone] = useState<Outcome | null>(null);
  const [isHeld, setIsHeld] = useState(false);
  const isGone = gone === outcome;
  useEffect(() => {
    if (isGone || isHeld) return;
    const timer = setTimeout(
      () => {
        setGone(outcome);
      },
      4000 + 60 * outcome.message.length,
    );
    return () => {
      clearTimeout(timer);
    };
  }, [outcome, isGone, isHeld]);
  if (isGone) return null;
  return (
    <div
      className="toast pointer-events-auto flex max-w-96 items-start gap-2.5 rounded-xl border border-edge bg-surface px-3.5 py-2.5 text-sm shadow-lg shadow-black/25"
      onPointerEnter={() => {
        setIsHeld(true);
      }}
      onPointerLeave={() => {
        setIsHeld(false);
      }}
    >
      <CircleCheck aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-emerald-solid" />
      <p className="min-w-0 wrap-break-word">{outcome.message}</p>
    </div>
  );
}
