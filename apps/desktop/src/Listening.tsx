import { useState } from "react";

import {
  allowMicrophone,
  openSettings,
  requestPermission,
  startListening,
  stopListening,
  type Voice,
} from "./ipc";
import { whereSoundGoes } from "./speech";
import { bad, button, muted, quietButton, sheet } from "./ui";
import { OutcomeText, useAction } from "./useAction";

interface Props {
  voice: Voice;
  /** The user gave the one permission, perhaps before Sky-Dev could listen. */
  allowed: boolean;
  /** Which provider gets what the user says, if it is one. */
  speech: string | null;
  /** This computer turns speech into text by itself. */
  speechHere: boolean;
}

/** What Sky-Dev made of what it heard, or why it does not listen. */
export function Listening({ voice, allowed, speech, speechHere }: Props) {
  const { problem, heard, note } = voice;
  return (
    <>
      {problem &&
        (problem.help === "agree" ? (
          // Without the first permission, the card for that one asks for both.
          allowed && <AllowListening soundGoes={whereSoundGoes(speech, speechHere)} />
        ) : (
          <Problem text={problem.text} help={problem.help} />
        ))}
      {/* Always there, so that screen readers say the changes. */}
      <div role="status">
        {!problem && (heard !== null || note !== null) && (
          <section aria-label="What Sky-Dev heard" className={sheet}>
            {heard !== null && <p className="wrap-break-word">“{heard}”</p>}
            {note !== null && <p className={`mt-1 first:mt-0 ${muted}`}>{note}</p>}
          </section>
        )}
      </div>
    </>
  );
}

const HELP = {
  retry: "Try again",
  settings: "Open Settings",
  microphone: "Open microphone settings",
};

function Problem({ text, help }: { text: string; help: keyof typeof HELP }) {
  const [failed, setFailed] = useState<string | null>(null);

  const act = async () => {
    setFailed(null);
    try {
      if (help === "retry") await startListening();
      else if (help === "settings") await openSettings();
      // Resolves to a message if the system's settings did not open.
      else setFailed(await requestPermission("microphone"));
    } catch {
      setFailed(
        "That did not work. Quit Sky-Dev from its icon next to the clock, then open it again.",
      );
    }
  };

  return (
    <section aria-label="Sky-Dev is not listening" className={sheet}>
      <p role="alert" className="wrap-break-word">
        {text}
      </p>
      <div className="mt-3 flex gap-2">
        <button type="button" className={button} onClick={() => void act()}>
          {HELP[help]}
        </button>
        <button type="button" className={quietButton} onClick={() => void stopListening()}>
          Not now
        </button>
      </div>
      {failed && (
        <p role="alert" className={`mt-2 ${bad}`}>
          {failed}
        </p>
      )}
    </section>
  );
}

/**
 * For someone who allowed Sky-Dev before it could listen. Everyone else agrees
 * to this in the one permission. Keep it in step with docs/PRIVACY.md.
 */
function AllowListening({ soundGoes }: { soundGoes: string }) {
  const { busy, outcome, run } = useAction();
  return (
    <section aria-labelledby="listen" className={sheet}>
      <h2 id="listen" className="font-medium">
        Let Sky-Dev listen?
      </h2>
      <p className={`mt-1 ${muted}`}>
        It uses your microphone while this bar is open, while it works on a task and while you hold
        the talk shortcut. {soundGoes} Sky-Dev does not keep the sound. You only allow this once.
      </p>
      <div className="mt-3 flex gap-2">
        <button
          type="button"
          className={button}
          disabled={busy}
          onClick={() =>
            void run(async () => {
              await allowMicrophone(true);
              await startListening();
              return null;
            })
          }
        >
          Allow listening
        </button>
        <button type="button" className={quietButton} onClick={() => void stopListening()}>
          Not now
        </button>
      </div>
      <OutcomeText outcome={outcome} />
    </section>
  );
}
