import { useCallback, useEffect, useId, useState } from "react";

import { setStartsAtLogin, startsAtLogin, type Choices, type Pace } from "./ipc";
import { ModePicker } from "./ModePicker";
import { NumberField } from "./NumberField";
import { button, card, field, muted, tick } from "./ui";
import { OutcomeText, useAction } from "./useAction";
import type { Save, useChoices } from "./useChoices";

const PACES: { id: Pace; name: string; description: string }[] = [
  {
    id: "careful",
    name: "Careful",
    description: "One step at a time, with a pause before each one, so that you can follow.",
  },
  {
    id: "normal",
    name: "Normal",
    description: "A short wait after each step. Good for most tasks.",
  },
  {
    id: "fast",
    name: "Fast",
    description: "As quick as the apps allow. Harder to follow.",
  },
];

const LONGEST = 2000;
/** From here on, the user sees how much is used. */
const NEARLY_FULL = 1500;

/** One of the parts below. */
const part = "mt-4 border-t border-neutral-200 pt-4 dark:border-neutral-700";

/** What Sky-Dev does, when it starts, how fast it works, what it is told and when it ends. */
export function Working({ choices, outcome, save }: ReturnType<typeof useChoices>) {
  const heading = useId();
  return (
    <section aria-labelledby={heading} className={`${card} mt-6 text-sm`}>
      <h2 id={heading} className="font-medium">
        How Sky-Dev works
      </h2>
      <OutcomeText outcome={outcome} />
      <ModePicker />
      <Start />
      <Speed choices={choices} save={save} />
      <Instructions saved={choices?.instructions} save={save} />
      <Limits choices={choices} save={save} />
    </section>
  );
}

function Start() {
  const [starts, setStarts] = useState<boolean | null>(null);
  const { outcome, run } = useAction();

  const look = useCallback(async () => {
    setStarts(await startsAtLogin());
    return null;
  }, []);
  useEffect(() => {
    const load = () => void run(look);
    load();
    // The system's own settings can change it too.
    window.addEventListener("focus", load);
    return () => {
      window.removeEventListener("focus", load);
    };
  }, [run, look]);

  return (
    <div className={part}>
      <label className="flex items-start gap-3">
        <input
          type="checkbox"
          className={`mt-0.5 ${tick}`}
          checked={starts ?? false}
          disabled={starts === null}
          onChange={(event) => {
            const wanted = event.target.checked;
            void run(async () => {
              await setStartsAtLogin(wanted);
              return look();
            });
          }}
        />
        Start Sky-Dev when I sign in to my computer
      </label>
      <OutcomeText outcome={outcome} />
    </div>
  );
}

interface PartProps {
  choices: Choices | null;
  save: Save;
}

function Speed({ choices, save }: PartProps) {
  const { outcome, run } = useAction();
  return (
    <fieldset className={part}>
      <legend className="float-left font-medium">Pace</legend>
      <div className="clear-both space-y-2.5 pt-2">
        {PACES.map(({ id, name, description }) => (
          <div key={id}>
            <label className="flex items-center gap-3">
              <input
                type="radio"
                name="pace"
                className={tick}
                aria-describedby={`about-${id}`}
                checked={choices?.pace === id}
                disabled={choices === null}
                onChange={() =>
                  void run(async () => {
                    await save({ pace: id });
                    return null;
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
      <OutcomeText outcome={outcome} />
    </fieldset>
  );
}

function Instructions({ saved, save }: { saved: string | undefined; save: Save }) {
  const { busy, outcome, run } = useAction();
  const about = useId();
  /** `null` until they change something. */
  const [typed, setTyped] = useState<string | null>(null);
  const text = typed ?? saved ?? "";
  const changed = typed !== null && typed !== saved;

  return (
    <form
      className={part}
      onSubmit={(event) => {
        event.preventDefault();
        void run(async () => {
          await save({ instructions: text });
          // They may have gone on typing.
          setTyped((newer) => (newer === text ? null : newer));
          return "Saved.";
        });
      }}
    >
      <label className="block font-medium">
        Your instructions
        <textarea
          rows={3}
          maxLength={LONGEST}
          placeholder="Write in British English. Never send anything on a Sunday."
          aria-describedby={about}
          className={`${field} mt-1 block field-sizing-content max-h-48 min-h-20 w-full font-normal`}
          disabled={saved === undefined}
          value={text}
          onChange={(event) => {
            setTyped(event.target.value);
          }}
        />
      </label>
      <p id={about} className={`mt-1 ${muted}`}>
        Sky-Dev sends this to your AI provider with every task, so do not write a password here.
        {text.length > NEARLY_FULL &&
          ` You have used ${text.length.toString()} of ${LONGEST.toString()} characters.`}
      </p>
      <button type="submit" className={`${button} mt-3`} disabled={!changed || busy}>
        Save
      </button>
      {/* "Saved" is about what is saved, and not about what is typed since. */}
      <OutcomeText outcome={changed && outcome?.worked ? null : outcome} />
    </form>
  );
}

function Limits({ choices, save }: PartProps) {
  const about = useId();
  const { outcome, run } = useAction();
  const keep = (change: Partial<Choices>) =>
    run(async () => {
      await save(change);
      return "Saved.";
    });
  return (
    <fieldset aria-describedby={about} className={part}>
      <legend className="float-left font-medium">A task ends after</legend>
      <div className="clear-both flex flex-wrap items-center gap-x-3 gap-y-2 pt-2">
        <NumberField
          after="steps"
          value={choices?.mostSteps}
          least={5}
          most={200}
          onSave={(mostSteps) => keep({ mostSteps })}
        />
        or
        <NumberField
          after="minutes"
          value={choices?.mostMinutes}
          least={1}
          most={120}
          onSave={(mostMinutes) => keep({ mostMinutes })}
        />
      </div>
      <p id={about} className={`mt-2 ${muted}`}>
        Whichever comes first. You can set 5 to 200 steps and 1 to 120 minutes. A guide has its own
        limits, because you set the pace there.
      </p>
      <OutcomeText outcome={outcome} />
    </fieldset>
  );
}
