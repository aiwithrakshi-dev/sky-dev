import { useCallback, useEffect, useState } from "react";

import { getPreferences, saveMode, type Mode } from "./ipc";
import { Row, Segmented } from "./kit";
import { MODES } from "./modes";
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
    window.addEventListener("focus", load);
    return () => {
      window.removeEventListener("focus", load);
    };
  }, [run, look]);

  const chosen = MODES.find(({ id }) => id === mode);
  return (
    <Row
      title="What it does with a task"
      about={`${chosen?.description ?? ""} A task that runs already keeps the way it began with.`}
      aboutId="about-mode"
      below={<OutcomeText outcome={outcome} />}
    >
      <Segmented
        label="What it does with a task"
        describedBy="about-mode"
        name="mode"
        options={MODES}
        value={mode}
        disabled={mode === null}
        onChange={(id) =>
          void run(async () => {
            await saveMode(id);
            return look();
          })
        }
      />
    </Row>
  );
}
