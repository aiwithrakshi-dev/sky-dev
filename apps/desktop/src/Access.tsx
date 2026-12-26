import { useEffect, useState } from "react";

import {
  allowControl,
  allowMicrophone,
  getPreferences,
  setCaution,
  type Caution,
  type Preferences,
} from "./ipc";
import { LISTENS_FOR_NAME } from "./speech";
import { card, muted, tick } from "./ui";
import { OutcomeText, useAction } from "./useAction";

const LEVELS: { id: Caution; name: string; description: string }[] = [
  {
    id: "dangerous",
    name: "Before dangerous steps",
    description:
      "Paying, deleting, sending, signing in, restarting, running a command, changing system settings, and when Sky-Dev is not sure what a step does.",
  },
  {
    id: "always",
    name: "Before every risky step",
    description:
      "Also before closing something, saving over a file or opening a terminal, and before buttons such as OK, Yes or Continue.",
  },
  {
    id: "never",
    name: "Never",
    description:
      "Sky-Dev does everything without asking. A mistake, or a web page that tricks it, can then cost you money or files. And anybody who can speak to Sky-Dev can have it do everything.",
  },
];

/** What Sky-Dev may do, and when it asks first. */
export function Access() {
  const [preferences, setPreferences] = useState<Preferences | null>(null);
  const { busy, outcome, run } = useAction();

  useEffect(() => {
    const load = () =>
      void run(async () => {
        setPreferences(await getPreferences());
        return null;
      });
    load();
    // The permission is also given in the card of the agent.
    window.addEventListener("focus", load);
    return () => {
      window.removeEventListener("focus", load);
    };
  }, [run]);

  const change = (save: () => Promise<unknown>) =>
    void run(async () => {
      await save();
      setPreferences(await getPreferences());
      return null;
    });

  return (
    <section className={`${card} mt-6 text-sm`}>
      <label className="flex items-start gap-3">
        <input
          type="checkbox"
          className={`mt-0.5 ${tick}`}
          checked={preferences?.allowed ?? false}
          disabled={preferences === null || busy}
          onChange={(event) => {
            const allowed = event.target.checked;
            change(() => allowControl(allowed));
          }}
        />
        <span className="font-medium">Sky-Dev may see my screen and use my mouse and keyboard</span>
      </label>
      <p className={`mt-2 pl-7 ${muted}`}>
        You allow this once. While it works, Sky-Dev sends what it sees to your AI provider. Use the
        mouse or keyboard to pause it, or press Esc twice to stop it. It can make mistakes, so stay
        at the computer.
      </p>

      <label className="mt-4 flex items-start gap-3">
        <input
          type="checkbox"
          className={`mt-0.5 ${tick}`}
          aria-describedby="about-listening"
          checked={preferences?.hears ?? false}
          // There is nothing to say to a Sky-Dev that may not do anything.
          disabled={!preferences?.allowed || busy}
          onChange={(event) => {
            const allowed = event.target.checked;
            change(() => allowMicrophone(allowed));
          }}
        />
        <span className="font-medium">Sky-Dev may listen through my microphone</span>
      </label>
      <p id="about-listening" className={`mt-2 pl-7 ${muted}`}>
        It listens while it is open, while it works on a task and while you hold the talk shortcut.
        {` ${LISTENS_FOR_NAME} `}
        Under Voice you see who turns what you say into text: this computer, which keeps the sound
        to itself, or a provider, which gets it. Sky-Dev does not store the sound.
      </p>

      <fieldset className="mt-4 border-t border-neutral-200 pt-4 dark:border-neutral-700">
        <legend className="float-left font-medium">Sky-Dev asks me first</legend>
        <div className="clear-both space-y-2.5 pt-2">
          {LEVELS.map(({ id, name, description }) => (
            <div key={id}>
              <label className="flex items-center gap-3">
                <input
                  type="radio"
                  name="caution"
                  className={tick}
                  aria-describedby={`about-${id}`}
                  checked={preferences?.caution === id}
                  disabled={preferences === null || busy}
                  onChange={() => {
                    change(() => setCaution(id));
                  }}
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
          Whatever you choose, Sky-Dev never types passwords or codes. It leaves those to you.
        </p>
      </fieldset>
      <OutcomeText outcome={outcome} />
    </section>
  );
}
