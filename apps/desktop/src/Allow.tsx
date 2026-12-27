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
  dangerous: "After that it only asks before dangerous steps, such as paying, deleting or sending.",
  always: "After that it asks before every risky step.",
  never: "After that it does not ask again, not even before it pays or deletes something.",
};

/**
 * The one permission. Keep it in step with docs/PRIVACY.md. Who gets what can be read at
 * once, and only the rest is in the part that opens. It has to be short: a laptop with
 * 1920 x 1080 at 150 percent has room for 480 units. It takes up to 460, and more only if
 * something was typed before.
 */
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
      {/* On a display that is too low for the card, the question stays in sight, and the
          list fades out under it. */}
      <h2
        id="allow"
        className="sticky -top-1 -mt-4 bg-white pt-4 text-base font-semibold after:pointer-events-none after:absolute after:inset-x-0 after:top-full after:h-3 after:bg-linear-to-b after:from-white dark:bg-neutral-900 dark:after:from-neutral-900"
      >
        {/* The card comes up without the keyboard, and a screen reader has to say so. */}
        <span role="alert">Allow Sky-Dev to use this computer?</span>
      </h2>
      <ul className="mt-3 space-y-2">
        <Line title="See your screen while it works on a task" />
        <Line title="Use your mouse and keyboard" />
        <Line
          title="Hear you while it is open or works on a task"
          text={`Also while you hold the talk shortcut. ${whereSoundGoes(speech, speechHere)}`}
        />
        {voiceBy !== null && (
          <Line
            title={`Speak with a voice of ${voiceBy}`}
            text={`${voiceBy} gets the text of everything that it says aloud.`}
          />
        )}
        <Line
          title={`Send what it sees to ${receivers.join(" and ")}`}
          text="Pictures of your screen, and what you ask. Nothing goes to us."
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
            {receivers.length > 1 && " The provider of your Decider model gets no pictures."}
          </li>
          <li>
            Password fields are not read, and known password managers are blacked out. Everything
            else on your displays can be in the pictures. Close what you do not want to share.
          </li>
          <li>
            {speechHere
              ? "What you ask aloud, as text and like something you type. The sound stays on this computer, and Sky-Dev does not keep it."
              : "What the microphone picks up while Sky-Dev listens, as short recordings of the parts that sound like speech. Sky-Dev does not keep the recordings. A request you say is handled like one you type."}
          </li>
          {voiceBy !== null && <li>What it says aloud can be about what is on your screen.</li>}
          <li>{LISTENS_FOR_NAME}</li>
          <li>
            What the provider keeps depends on your agreement with it. If you choose another one
            later, it goes there instead.
          </li>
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

function Line({ title, text }: { title: string; text?: string }) {
  return (
    <li className="flex gap-3">
      <span className="mt-0.5 grid size-5 shrink-0 place-items-center rounded-full bg-teal-700 text-white [&>svg]:size-3.5">
        <CheckIcon />
      </span>
      <span>
        <span className="block font-medium">{title}</span>
        {text && <span className={muted}>{text}</span>}
      </span>
    </li>
  );
}
