import { AudioLines, Mic, Monitor, MousePointer2, Send, type LucideIcon } from "lucide-react";

import { closeAgent, type Caution } from "./ipc";
import { Tile, type Hue } from "./kit";
import { Sheet } from "./Sheet";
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
  essentials:
    "After that it only asks before paying, signing in, shutting down, or deleting something for good.",
  dangerous: "After that it only asks before sensitive steps, such as paying, deleting or sending.",
  always: "After that it asks before every risky step.",
  never: "After that it only asks before it pays, and not even before it deletes something.",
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
    <Sheet state={{ hue: "amber", label: "Needs your OK" }} aria-labelledby="allow">
      <h2 id="allow" className="text-base font-medium">
        {/* The card comes up without the keyboard, and a screen reader has to say so. */}
        <span role="alert">Allow Sky-Dev to use this computer?</span>
      </h2>
      <ul className="mt-3 space-y-2.5">
        <Line hue="sky" icon={Monitor} title="See your screen while it works on a task" />
        <Line hue="orange" icon={MousePointer2} title="Use your mouse and keyboard" />
        <Line
          hue="pink"
          icon={Mic}
          title="Hear you while it is open or works on a task"
          text={`Also while you hold the talk shortcut. ${whereSoundGoes(speech, speechHere)}`}
        />
        {voiceBy !== null && (
          <Line
            hue="violet"
            icon={AudioLines}
            title={`Speak with a voice of ${voiceBy}`}
            text={`${voiceBy} gets the text of everything that it says aloud.`}
          />
        )}
        <Line
          hue="indigo"
          icon={Send}
          title={`Send what it sees to ${receivers.join(" and ")}`}
          text="Pictures of your screen, and what you ask. Nothing goes to us."
        />
      </ul>
      <p className={`mt-3 text-xs ${muted}`}>
        You only allow this once. {AFTERWARDS[caution]} It never types passwords, and pressing Esc
        twice stops it.
      </p>
      <details className={`mt-2 text-xs ${muted}`}>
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
      <div className="sticky bottom-0 mt-3 flex flex-row-reverse gap-2 bg-surface pt-1">
        <button type="button" className={button} disabled={busy} onClick={onAllow}>
          Allow
        </button>
        <button type="button" className={quietButton} onClick={() => void closeAgent()}>
          Not now
        </button>
      </div>
    </Sheet>
  );
}

interface LineProps {
  hue: Hue;
  icon: LucideIcon;
  title: string;
  text?: string;
}

const Line = ({ hue, icon, title, text }: LineProps) => (
  <li className="flex items-center gap-3">
    <Tile small hue={hue} icon={icon} />
    <span className="min-w-0 flex-1">
      <span className="block font-medium">{title}</span>
      {text && <span className={`block text-xs ${muted}`}>{text}</span>}
    </span>
  </li>
);
