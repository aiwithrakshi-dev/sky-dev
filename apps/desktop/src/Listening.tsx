import { MicOff } from "lucide-react";
import { useState } from "react";

import {
  allowMicrophone,
  openSettings,
  requestPermission,
  startListening,
  type Voice,
} from "./ipc";
import { LISTENS_FOR_NAME, whereSoundGoes } from "./speech";
import { Tile } from "./kit";
import { Sheet } from "./Sheet";
import { bad, button, muted, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";

type Trouble = NonNullable<Voice["problem"]>;

interface Props {
  problem: Trouble;
  /** Which provider gets what the user says, if it is one. */
  speech: string | null;
  /** This computer turns speech into text by itself. */
  speechHere: boolean;
  onPutAway: () => void;
}

/** Why Sky-Dev does not listen, and what helps. */
export const Listening = ({ problem, speech, speechHere, onPutAway }: Props) =>
  problem.help === "agree" ? (
    <AllowListening soundGoes={whereSoundGoes(speech, speechHere)} onPutAway={onPutAway} />
  ) : (
    <Problem key={problem.text} text={problem.text} help={problem.help} onPutAway={onPutAway} />
  );

const HELP: Record<Exclude<Trouble["help"], "agree">, string> = {
  retry: "Try again",
  settings: "Open Settings",
  voice: "Open Settings",
  name: "Open Settings",
  microphone: "Open microphone settings",
};

interface ProblemProps {
  text: string;
  help: keyof typeof HELP;
  onPutAway: () => void;
}

function Problem({ text, help, onPutAway }: ProblemProps) {
  const [failed, setFailed] = useState<string | null>(null);

  const act = async () => {
    setFailed(null);
    try {
      if (help === "retry") await startListening();
      else if (help === "settings") await openSettings("Providers & models");
      else if (help === "voice") await openSettings("Voice");
      else if (help === "name") await openSettings("Name & voice");
      // Resolves to a message if the system's settings did not open.
      else setFailed(await requestPermission("microphone"));
    } catch {
      setFailed(
        "That did not work. Quit Sky-Dev from its icon next to the clock, then open it again.",
      );
    }
  };

  return (
    <Sheet state={{ hue: "red", label: "Not listening" }} aria-label="Sky-Dev is not listening">
      <div className="flex gap-3.5">
        <Tile hue="red" icon={MicOff} />
        <p role="alert" className="min-w-0 flex-1 self-center wrap-break-word">
          {text}
        </p>
      </div>
      <div className="mt-3 flex flex-row-reverse flex-wrap gap-2">
        <button type="button" className={button} onClick={() => void act()}>
          {HELP[help]}
        </button>
        <button type="button" className={quietButton} onClick={onPutAway}>
          Not now
        </button>
      </div>
      {failed && (
        <p role="alert" className={`mt-2 ${bad}`}>
          {failed}
        </p>
      )}
    </Sheet>
  );
}

/**
 * For someone who allowed Sky-Dev before it could listen. Everyone else agrees
 * to this in the one permission. Keep it in step with docs/PRIVACY.md.
 */
function AllowListening({ soundGoes, onPutAway }: { soundGoes: string; onPutAway: () => void }) {
  const { busy, outcome, run } = useAction();
  return (
    <Sheet state={{ hue: "amber", label: "Needs your OK" }} aria-labelledby="listen">
      <h2 id="listen" className="text-base font-medium">
        <span role="alert">Let Sky-Dev listen?</span>
      </h2>
      <p className={`mt-1 ${muted}`}>
        It uses your microphone while it is open, while it works on a task and while you hold the
        talk shortcut. {soundGoes} {LISTENS_FOR_NAME} Sky-Dev does not keep the sound. You only
        allow this once.
      </p>
      <div className="mt-3 flex flex-row-reverse flex-wrap gap-2">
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
        <button type="button" className={quietButton} onClick={onPutAway}>
          Not now
        </button>
      </div>
      <OutcomeText outcome={outcome} />
    </Sheet>
  );
}
