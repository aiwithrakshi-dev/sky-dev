import { useCallback, useState } from "react";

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

/** Always present, so that screen readers announce changes. */
export function OutcomeText({ outcome }: { outcome: Outcome | null }) {
  return (
    <div role="status" className="text-sm">
      {outcome && <p className={`mt-3 ${outcome.worked ? good : bad}`}>{outcome.message}</p>}
    </div>
  );
}
