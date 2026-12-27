import { Zap } from "lucide-react";
import { useEffect, useRef } from "react";

import { pauseTask, type Task } from "./ipc";
import { currentStep, isRunning } from "./task";

/** Typed again in a moment. */
const SHORT = 16;

interface Props {
  task: Task;
  text: string;
  onText: (change: (text: string) => string) => void;
  /** The keyboard is in the line now, or something has been typed there. */
  onUse: (isTyping: boolean) => void;
  /** Something is on its way already. */
  busy: boolean;
  /** Grows each time that the user asks for the line. */
  asked: number;
  /** Returns whether it got through. */
  onSend: (text: string) => Promise<boolean>;
}

/** Whether words answer the question that is open. */
export const asksInWords = ({ question }: Task) =>
  question !== null && question.permission === null && question.budget === null;

/** One line to type in. Enter sends it. */
export function TypeLine({ task, text, onText, onUse, busy, asked, onSend }: Props) {
  const box = useRef<HTMLTextAreaElement>(null);
  const running = isRunning(task);
  const guides = running && task.mode === "guide";
  const { question } = task;
  // What is typed now may be a password, and nobody is to get that.
  const isAtASecret =
    guides &&
    (task.phase === "yourTurn" || task.phase === "paused") &&
    currentStep(task).step?.theirs === true;
  const isTheirs = question ? question.theirs !== null : isAtASecret;
  let label = "What should Sky-Dev do?";
  if (isTheirs) label = question ? "Do this in the app first" : "Type it in the app";
  else if (asksInWords(task)) label = "Your answer";
  else if (guides) label = "Ask about this step";
  else if (running) label = "Change the task";
  const canSend = text.trim() !== "" && !busy && !isTheirs;

  // The line is there for typing into it. It takes the keyboard from nothing
  // else in the card, unless the user has asked for it. It is always in sight, and
  // the card above it must not move for it.
  useEffect(() => {
    if (asked > 0) box.current?.focus({ preventScroll: true });
  }, [asked]);
  useEffect(() => {
    const focus = () => {
      if (document.activeElement === document.body) box.current?.focus({ preventScroll: true });
    };
    focus();
    window.addEventListener("focus", focus);
    return () => {
      window.removeEventListener("focus", focus);
    };
  }, []);

  // Sky-Dev would go on clicking while the user types, and the next word would
  // land in another app. Nor does the time for a yes run out meanwhile.
  const holdOn = () => {
    const uses = task.mode === "control" || task.mode === "background" || question !== null;
    if (task.phase === "working" && uses && !asksInWords(task)) void pauseTask();
  };

  const send = () => {
    if (!canSend) return;
    onText(() => "");
    // What did not get through is not lost, unless it was a word like "yes".
    void onSend(text).then((worked) => {
      if (!worked && text.length > SHORT) onText((newer) => newer || text);
    });
  };

  return (
    <form
      className="sticky bottom-0 z-10 my-1 flex items-center rounded-[20px] border border-edge bg-surface shadow-lg shadow-black/25 focus-within:border-focus"
      onSubmit={(event) => {
        event.preventDefault();
        send();
      }}
    >
      <Zap aria-hidden="true" className="ml-4 size-5 shrink-0 text-soft" strokeWidth={1.75} />
      <textarea
        ref={box}
        aria-label={label}
        placeholder={label}
        rows={1}
        disabled={isTheirs}
        className="field-sizing-content max-h-24 min-w-0 flex-1 resize-none rounded-[20px] bg-transparent py-3.5 pr-4 pl-3 text-base leading-5 outline-none placeholder:text-faint"
        value={text}
        onFocus={() => {
          onUse(false);
        }}
        onChange={(event) => {
          const typed = event.target.value;
          if (typed !== "") {
            holdOn();
            onUse(true);
          }
          onText(() => typed);
        }}
        onPointerDown={holdOn}
        onKeyDown={(event) => {
          // Enter also confirms a word in Japanese and Chinese input.
          if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
            event.preventDefault();
            send();
          }
        }}
      />
    </form>
  );
}
