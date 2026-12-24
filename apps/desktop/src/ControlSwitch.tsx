import { useEffect, useState } from "react";

import { allowControl, getPreferences } from "./ipc";
import { card, muted } from "./ui";
import { OutcomeText, useAction } from "./useAction";

export function ControlSwitch() {
  const [allowed, setAllowed] = useState<boolean | null>(null);
  const { busy, outcome, run } = useAction();

  useEffect(() => {
    void run(async () => {
      setAllowed((await getPreferences()).controlAllowed);
      return null;
    });
  }, [run]);

  return (
    <section className={`${card} mt-6 text-sm`}>
      <label className="flex items-start gap-3">
        <input
          type="checkbox"
          className="mt-1 accent-teal-700"
          checked={allowed ?? false}
          disabled={allowed === null || busy}
          onChange={(event) => {
            const wanted = event.target.checked;
            void run(async () => {
              await allowControl(wanted);
              setAllowed(wanted);
              return null;
            });
          }}
        />
        <span className="font-medium">Let Sky-Dev use my mouse and keyboard</span>
      </label>
      <div className={`mt-2 space-y-2 pl-7 ${muted}`}>
        <p>
          Turns on Control mode. Sky-Dev then clicks and types like you do. It asks you before it
          sends, deletes, buys, closes or changes important things, and never enters passwords.
        </p>
        <p>
          It can still make mistakes, so stay at the computer. Use the mouse or keyboard to pause
          it, or press Esc twice to stop it.
        </p>
      </div>
      <OutcomeText outcome={outcome} />
    </section>
  );
}
