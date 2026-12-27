import { CheckIcon } from "./icons";
import { closeAgent, type Caution } from "./ipc";
import { LISTENS_FOR_NAME, whereSoundGoes } from "./speech";
import { button, muted, quietButton } from "./ui";

interface Props {
  /** Who gets what Sky-Dev sees. */
  receivers: string[];
  /** Which provider gets what the user says, if it is one. */
  speech: string | null;
  /** This computer turns speech into text by itself. */
  speechHere: boolean;
  /** Which provider gets the text of what Sky-Dev says aloud, if it is one. */
  voiceBy: string | null;
  caution: Caution;
  /** What the user typed before allowing. It starts once they do. */
  pending: string | null;
  busy: boolean;
  onAllow: () => void;
}

const AFTERWARDS: Record<Caution, string> = {
  dangerous:
    "After that it only asks before dangerous steps, such as paying, deleting or sending, and when it is not sure what a step does.",
  always: "After that it asks before every risky step.",
  never: "After that it does not ask again, not even before it pays or deletes something.",
};

/** The one permission. Keep it in step with docs/PRIVACY.md. */
export function Allow({
  receivers,
  speech,
  speechHere,
  voiceBy,
  caution,
  pending,
  busy,
  onAllow,
}: Props) {
  return (
    <section aria-labelledby="allow">
      <h2 id="allow" className="text-base font-semibold">
        Allow Sky-Dev to use this computer?
      </h2>
      <ul className="mt-3 space-y-2.5">
        <Line
          title="See your screen"
          text="It takes pictures of your displays while it works on a task."
        />
        <Line title="Use your mouse and keyboard" text="It clicks and types for you." />
        <Line
          title="Hear you"
          text={`It listens while it is open, while it works on a task and while you hold the talk shortcut. ${whereSoundGoes(speech, speechHere)} ${LISTENS_FOR_NAME}`}
        />
        {voiceBy !== null && (
          <Line
            title={`Speak with a voice of ${voiceBy}`}
            text={`${voiceBy} gets the text of everything that it says aloud. That can be about what is on your screen.`}
          />
        )}
        <Line
          title={`Send what it sees to ${receivers.join(" and ")}`}
          text="Straight to the AI provider you chose. Nothing goes to us."
        />
      </ul>
      <p className={`mt-3 ${muted}`}>
        You only allow this once. {AFTERWARDS[caution]} It never types passwords, and pressing Esc
        twice stops it.
      </p>
      <details className={`mt-2 ${muted}`}>
        <summary className="cursor-pointer underline">What exactly is sent?</summary>
        <ul className="mt-2 list-disc space-y-1 pl-5">
          <li>
            Pictures of all your displays, the names and contents of the controls in the window in
            front, and what you ask.
          </li>
          <li>Password fields are not read, and known password managers are blacked out.</li>
          <li>
            {speechHere
              ? "What you ask aloud, as text and like something you type. The sound stays on this computer, and Sky-Dev does not keep it."
              : "What the microphone picks up while Sky-Dev listens, as short recordings of the parts that sound like speech. Sky-Dev does not keep the recordings. A request you say is handled like one you type."}
          </li>
          <li>
            Everything else on your displays can be in the pictures. Close what you do not want to
            share.
          </li>
          <li>What the provider keeps depends on your agreement with it.</li>
          <li>If you choose another provider in Settings later, it is sent there instead.</li>
        </ul>
      </details>
      {pending !== null && (
        <p className="mt-3 wrap-break-word">
          Then Sky-Dev starts: <span className="font-medium">{pending}</span>
        </p>
      )}
      <div className="mt-4 flex gap-2">
        <button type="button" className={button} disabled={busy} onClick={onAllow}>
          Allow
        </button>
        <button type="button" className={quietButton} onClick={() => void closeAgent()}>
          Not now
        </button>
      </div>
    </section>
  );
}

function Line({ title, text }: { title: string; text: string }) {
  return (
    <li className="flex gap-3">
      <span className="mt-0.5 grid size-5 shrink-0 place-items-center rounded-full bg-teal-700 text-white [&>svg]:size-3.5">
        <CheckIcon />
      </span>
      <span>
        <span className="block font-medium">{title}</span>
        <span className={muted}>{text}</span>
      </span>
    </li>
  );
}
