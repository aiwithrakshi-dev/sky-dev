import { useCallback, useEffect, useState } from "react";

import { getPreferences, saveMode, type Mode } from "./ipc";
import { MODES } from "./modes";
import { muted, tick } from "./ui";
import { OutcomeText, useAction } from "./useAction";

/** What Sky-Dev does with every new task, typed or spoken. */
export function ModePicker() {
  const [mode, setMode] = useState<Mode | null>(null);
  const { outcome, run } = useAction();

  const look = useCallback(async () => {
    setMode((await getPreferences()).mode);
    return null;
  }, []);
  useEffect(() => {
    const load = () => void run(look);
    load();
    // The first permission changes it too.
    window.addEventListener("focus", load);
    return () => {
      window.removeEventListener("focus", load);
    };
  }, [run, look]);

  return (
    <fieldset className="mt-3">
      <legend className="float-left font-medium">What Sky-Dev does with a task</legend>
      <div className="clear-both space-y-2.5 pt-2">
        {MODES.map(({ id, name, description }) => (
          <div key={id}>
            <label className="flex items-center gap-3">
              <input
                type="radio"
                name="mode"
                className={tick}
                aria-describedby={`about-${id}`}
                checked={mode === id}
                disabled={mode === null}
                onChange={() =>
                  void run(async () => {
                    await saveMode(id);
                    return look();
                  })
                }
              />
              {name}
            </label>
            <p id={`about-${id}`} className={`pl-7 ${muted}`}>
              {description}
            </p>
          </div>
        ))}
      </div>
      <p className={`mt-3 ${muted}`}>
        A task that runs already keeps the way it began with. A question that needs nothing done is
        simply answered.
      </p>
      <OutcomeText outcome={outcome} />
    </fieldset>
  );
}
