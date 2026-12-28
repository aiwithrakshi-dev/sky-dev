import {
  CircleX,
  CreditCard,
  FileWarning,
  KeyRound,
  Power,
  Send,
  Settings2,
  ShieldAlert,
  SquareTerminal,
  Trash2,
  Wallet,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";

import { answer, openSettings, type Question, type Risk } from "./ipc";
import { Bar, Tile } from "./kit";
import { Sheet } from "./Sheet";
import { button as mainButton, ghostButton, link, muted, quietButton } from "./ui";

interface Asked {
  title: string;
  icon: LucideIcon;
}

const UNKNOWN: Asked = { title: "Allow this step?", icon: ShieldAlert };
/** What is asked, by what could happen. */
const RISKS: Partial<Record<Risk, Asked>> = {
  send: { title: "Send this?", icon: Send },
  delete: { title: "Delete this?", icon: Trash2 },
  erase: { title: "Delete this for good?", icon: Trash2 },
  notAsked: { title: "You did not ask for this. Do it?", icon: ShieldAlert },
  pay: { title: "Pay for this?", icon: CreditCard },
  credentials: { title: "Sign in here?", icon: KeyRound },
  close: { title: "Close this?", icon: CircleX },
  powerOff: { title: "End programs or restart?", icon: Power },
  systemSettings: { title: "Change a system setting?", icon: Settings2 },
  someSetting: { title: "Change a system setting?", icon: Settings2 },
  protection: { title: "Change what protects your computer?", icon: ShieldAlert },
  terminal: { title: "Open a window for commands?", icon: SquareTerminal },
  shell: { title: "Run a command?", icon: SquareTerminal },
  overwrite: { title: "Replace a file?", icon: FileWarning },
};
/** These have a switch in the settings. */
const SWITCHED: Risk[] = ["send", "delete", "close", "shell"];

const Detail = ({ name, children }: { name: string; children: ReactNode }) => (
  <div className="flex gap-3 py-2">
    <dt className={`w-20 shrink-0 ${muted}`}>{name}</dt>
    <dd className="max-h-28 min-w-0 flex-1 overflow-y-auto font-medium wrap-break-word whitespace-pre-wrap">
      {children}
    </dd>
  </div>
);

interface Props {
  question: Question;
  /** No time runs out: the task is paused, or the question waits by itself. */
  held: boolean;
  /** The line to type in is below the card, and stays in sight as well. */
  hasLine: boolean;
}

export function QuestionCard({ question, held, hasLine }: Props) {
  // In sight as well if the display is too low for the whole card.
  const buttons = `sticky mt-2 flex flex-wrap justify-end gap-2 bg-surface pt-2 ${hasLine ? "bottom-15" : "bottom-0"}`;
  const reply = (button: Parameters<typeof answer>[1]) => () => void answer(question.id, button);

  // The card comes up without the keyboard. Screen readers say an alert all the same, but an
  // alert dialog only to whoever is in it. The seconds that go by are not part of it.
  if (question.permission) {
    const { app, window, risk, reason, seconds, onlyShows, number } = question.permission;
    const { title: asks, icon } = (risk && RISKS[risk]) ?? UNKNOWN;
    // Without a place, it is about no single step, and its words are the question.
    const isStep = app !== "" || window !== "" || risk !== null;
    return (
      <Sheet state={{ hue: "amber", label: "Needs your OK" }} aria-labelledby="question">
        <div role="alert">
          <div className="flex gap-3.5">
            <Tile hue="amber" icon={icon} />
            <div className="min-w-0 flex-1">
              <h2 id="question" className={title}>
                {onlyShows ? "Do you want to see how?" : isStep ? asks : question.text}
              </h2>
              <p className={`mt-0.5 ${muted}`}>Sky-Dev asks because {reason}.</p>
            </div>
          </div>
          {isStep && (
            <dl className="mt-3 rounded-xl border border-line bg-subtle px-3.5 py-1 [&>*]:border-line [&>*+*]:border-t">
              {app !== "" && <Detail name="App">{app}</Detail>}
              {window !== "" && window !== app && <Detail name="Window">{window}</Detail>}
              <Detail name={onlyShows ? "Next step" : "Action"}>{question.text}</Detail>
            </dl>
          )}
          {onlyShows && (
            // Also said aloud, in agent/person.rs.
            <p className="mt-2 text-amber-ink">
              Web pages and callers who want this are often trying to trick you.
            </p>
          )}
        </div>
        {number !== null && (
          // Never read out by Sky-Dev itself: whoever says it has seen the question. It is
          // outside of the alert, or a screen reader would tell it to the microphone.
          <p className="mt-3">
            To allow it with your voice, say yes and{" "}
            <strong className="rounded-md bg-hover px-2 py-0.5 text-base tracking-wide tabular-nums">
              {number}
            </strong>
          </p>
        )}
        <Countdown seconds={seconds} held={held} />
        <div className={buttons}>
          {risk !== null && SWITCHED.includes(risk) && (
            <button
              type="button"
              className={`${link} mr-auto self-center text-xs`}
              onClick={() => void openSettings("Modes & safety")}
            >
              Choose when it asks
            </button>
          )}
          <button type="button" className={quietButton} onClick={reply("no")}>
            {onlyShows ? "Do not show it" : "Deny"}
          </button>
          <button type="button" className={mainButton} onClick={reply("yes")}>
            {onlyShows ? "Show me" : "Allow once"}
          </button>
        </div>
      </Sheet>
    );
  }
  if (question.budget) {
    const { limit, spent } = question.budget;
    return (
      <Sheet state={{ hue: "amber", label: "Needs your OK" }} aria-labelledby="question">
        <div role="alert" className="flex gap-3.5">
          <Tile hue="amber" icon={Wallet} />
          <div className="min-w-0 flex-1">
            <h2 id="question" className={title}>
              {question.text}
            </h2>
            <p className={`mt-0.5 ${muted}`}>
              Today you have spent {spent} of {limit}. The task waits for you.
            </p>
          </div>
        </div>
        <div className={buttons}>
          <button type="button" className={quietButton} onClick={reply("no")}>
            Stop here
          </button>
          <button type="button" className={mainButton} onClick={reply("yes")}>
            Go on
          </button>
        </div>
      </Sheet>
    );
  }
  const { theirs } = question;
  let how = "Say your answer, or type it below.";
  if (theirs === "surely")
    how = "Do it in the app itself. Sky-Dev does not take passwords or codes.";
  else if (theirs)
    how = "Enter passwords and codes only in the app itself. Sky-Dev does not take them.";
  return (
    <Sheet
      state={{ hue: "amber", label: theirs === null ? "Asks you" : "Your turn" }}
      aria-labelledby="question"
    >
      <div role="alert">
        <h2 id="question" className={title}>
          {question.text}
        </h2>
        <p className="mt-1">{how}</p>
      </div>
      <div className={buttons}>
        <button type="button" className={ghostButton} onClick={reply("no")}>
          {theirs === "perhaps" ? "No" : "Skip"}
        </button>
        {theirs === "perhaps" && (
          <button type="button" className={quietButton} onClick={reply("yes")}>
            Yes
          </button>
        )}
        {theirs && (
          <button type="button" className={mainButton} onClick={reply("done")}>
            I have done it
          </button>
        )}
        {theirs === "perhaps" && (
          <button type="button" className={quietButton} onClick={reply("noSecret")}>
            It is no password or code
          </button>
        )}
      </div>
    </Sheet>
  );
}

/** It may name a whole letter, and the buttons have to stay in sight. */
const title = "max-h-40 overflow-y-auto text-base font-medium wrap-break-word whitespace-pre-wrap";

/** Only shows the time. Rust decides when it is over. */
function Countdown({ seconds, held }: { seconds: number; held: boolean }) {
  const [left, setLeft] = useState(seconds);
  useEffect(() => {
    if (held) return;
    const timer = setInterval(() => {
      setLeft((left) => Math.max(0, left - 1));
    }, 1000);
    return () => {
      clearInterval(timer);
    };
  }, [held]);
  return (
    <div className="mt-3 space-y-1.5">
      <p className={`text-xs tabular-nums ${muted}`}>
        {held
          ? "Take your time. The question waits."
          : `No answer in ${left.toString()} seconds means no.`}
      </p>
      <Bar part={left / Math.max(1, seconds)} className="bg-amber-solid transition-[width]" />
    </div>
  );
}
