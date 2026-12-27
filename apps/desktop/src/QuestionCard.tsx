import { useEffect, useState } from "react";

import { answer, type Question } from "./ipc";
import { Sheet } from "./Sheet";
import { button as mainButton, ghostButton, muted, quietButton } from "./ui";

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
    const { reason, seconds, onlyShows, number } = question.permission;
    return (
      <Sheet state={{ hue: "amber", label: "Needs your OK" }} aria-labelledby="question">
        <div role="alert">
          <h2 id="question" className={title}>
            {onlyShows && "The next step is: "}
            {question.text}
          </h2>
          {onlyShows ? (
            <>
              <p className="mt-1">Do you want to see how? Sky-Dev asks because {reason}.</p>
              {/* Also said aloud, in agent/person.rs. */}
              <p className="mt-1 text-amber-ink">
                Web pages and callers who want this are often trying to trick you.
              </p>
            </>
          ) : (
            <p className="mt-1">Allow this? Sky-Dev asks because {reason}.</p>
          )}
        </div>
        {number !== null && (
          // Never read out by Sky-Dev itself: whoever says it has seen the question. It is
          // outside of the alert, or a screen reader would tell it to the microphone.
          <p className="mt-2">
            To allow it with your voice, say yes and{" "}
            <strong className="rounded-md bg-hover px-2 py-0.5 text-base tracking-wide tabular-nums">
              {number}
            </strong>
          </p>
        )}
        <Countdown seconds={seconds} held={held} />
        <div className={buttons}>
          <button type="button" className={quietButton} onClick={reply("no")}>
            {onlyShows ? "Do not show it" : "Do not allow"}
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
        <div role="alert">
          <h2 id="question" className={title}>
            {question.text}
          </h2>
          <p className="mt-1">
            Today you have spent {spent} of {limit}. The task waits for you.
          </p>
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
    <p className={`mt-1 tabular-nums ${muted}`}>
      {held
        ? "Take your time. The question waits."
        : `No answer in ${left.toString()} seconds means no.`}
    </p>
  );
}
