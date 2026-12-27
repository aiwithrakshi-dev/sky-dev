import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState, type ReactNode } from "react";

import {
  CheckIcon,
  CloseIcon,
  MarkIcon,
  MicIcon,
  PauseIcon,
  PlayIcon,
  QuietIcon,
  SendIcon,
  StopIcon,
} from "./icons";
import {
  continueTask,
  didIt,
  hidePanel,
  pauseTask,
  startListening,
  stopListening,
  stopSpeaking,
  stopTask,
  type Task,
  type Voice,
} from "./ipc";
import { currentStep, isRunning } from "./task";

/** Typed again in a moment. */
const SHORT = 16;

interface Props {
  task: Task;
  voice: Voice;
  busy: boolean;
  /** Nothing can start yet, for example because no model is chosen. */
  blocked: boolean;
  /** The user has allowed Sky-Dev to work, so the microphone can be asked for. */
  canListen: boolean;
  optionsOpen: boolean;
  onOptions: () => void;
  /** Starts a task, or changes the one that is running. */
  /** Returns whether it got through. */
  onSend: (text: string) => Promise<boolean>;
}

const round = "grid size-10 shrink-0 place-items-center rounded-full transition-colors";
const main = `${round} bg-teal-700 text-white hover:bg-teal-800`;
const quiet = `${round} text-neutral-600 hover:bg-neutral-100 dark:text-neutral-300 dark:hover:bg-neutral-800`;

/** One line to type in or talk to, with play, pause and stop. */
export function Bar({
  task,
  voice,
  busy,
  blocked,
  canListen,
  optionsOpen,
  onOptions,
  onSend,
}: Props) {
  const [text, setText] = useState("");
  const box = useRef<HTMLTextAreaElement>(null);
  const running = isRunning(task);
  const guides = running && task.mode === "guide";
  const listening = voice.state !== "off";
  const { question } = task;
  const asksInWords = question !== null && question.permission === null && question.budget === null;
  // What is typed now may be a password, and nobody is to get that.
  const isAtASecret =
    guides &&
    (task.phase === "yourTurn" || task.phase === "paused") &&
    currentStep(task).step?.theirs === true;
  const isTheirs = question ? question.theirs !== null : isAtASecret;
  let label = "What should Sky-Dev do?";
  if (isTheirs) label = question ? "Do this in the app first" : "Type it in the app";
  else if (asksInWords) label = "Your answer";
  else if (guides) label = "Ask about this step";
  else if (running) label = "Change the task";
  const canSend = text.trim() !== "" && !busy && !blocked && !isTheirs;

  // Opening the pill is for typing into it.
  useEffect(() => {
    const focus = () => box.current?.focus();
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
    if (task.phase === "working" && uses && !asksInWords) void pauseTask();
  };

  const send = () => {
    if (!canSend) return;
    setText("");
    // What did not get through is not lost, unless it was a word like "yes".
    void onSend(text).then((worked) => {
      if (!worked && text.length > SHORT) setText((newer) => newer || text);
    });
  };

  return (
    <form
      className="my-1 flex min-h-14 items-center gap-1 rounded-[28px] border border-neutral-200 bg-white py-1.5 pr-2 pl-1 shadow-lg shadow-black/20 focus-within:border-teal-600 dark:border-neutral-700 dark:bg-neutral-900 dark:focus-within:border-teal-500"
      onSubmit={(event) => {
        event.preventDefault();
        send();
      }}
    >
      <span
        data-tauri-drag-region
        title="Drag to move"
        className="flex h-10 w-4 shrink-0 cursor-grab items-center justify-center"
      >
        <span className="pointer-events-none h-5 w-1 rounded-full bg-neutral-300 dark:bg-neutral-600" />
      </span>
      <button
        type="button"
        title="Options"
        aria-label="Options"
        aria-expanded={optionsOpen}
        className={`${round} text-teal-700 hover:bg-neutral-100 dark:text-teal-400 dark:hover:bg-neutral-800`}
        onClick={onOptions}
      >
        <MarkIcon />
      </button>
      <State task={task} voice={voice} />
      <textarea
        ref={box}
        aria-label={label}
        placeholder={listening && !running ? "Say or type what Sky-Dev should do" : label}
        rows={1}
        disabled={isTheirs}
        className="field-sizing-content max-h-24 min-w-0 flex-1 resize-none bg-transparent px-2 py-2.5 text-[15px] leading-5 outline-none placeholder:text-neutral-500 dark:placeholder:text-neutral-400"
        value={text}
        onChange={(event) => {
          const typed = event.target.value;
          // Whoever starts to type a request is not going to say it, and the
          // keys should not be heard as one. During a task Sky-Dev goes on
          // listening for "stop".
          if (text === "" && typed !== "" && listening && !running) void stopListening();
          if (typed !== "") holdOn();
          setText(typed);
        }}
        onPointerDown={holdOn}
        onKeyDown={(event) => {
          // Enter also confirms a word in Japanese and Chinese input.
          if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
            event.preventDefault();
            send();
          }
          // Out of the way, as a search bar goes. A task is never stopped
          // by this.
          if (event.key === "Escape" && !running) void hidePanel();
        }}
      />
      {voice.speaking && (
        <RoundButton name="Stop speaking" look={quiet} onClick={stopSpeaking}>
          <QuietIcon />
        </RoundButton>
      )}
      <MicButton voice={voice} disabled={!canListen} />
      {running ? (
        <>
          {text.trim() !== "" && (
            <button type="submit" title="Send" aria-label="Send" className={quiet}>
              <SendIcon />
            </button>
          )}
          {guides && (
            // Always in the same place, so that it can be found without
            // looking.
            <button
              type="button"
              title={task.away ? "Go on where you are now" : undefined}
              disabled={task.phase !== "yourTurn" && !(task.away && task.phase === "working")}
              className="flex h-10 shrink-0 items-center gap-1 rounded-full bg-teal-700 pr-3.5 pl-2.5 font-medium text-white transition-colors hover:bg-teal-800 disabled:bg-neutral-200 disabled:text-neutral-500 dark:disabled:bg-neutral-700 dark:disabled:text-neutral-400"
              onClick={() => void didIt()}
            >
              <CheckIcon />
              {task.away ? "Go on here" : "I did it"}
            </button>
          )}
          {task.phase === "paused" ? (
            <RoundButton name="Play" look={main} onClick={continueTask}>
              <PlayIcon />
            </RoundButton>
          ) : (
            <RoundButton name="Pause" look={guides ? quiet : main} onClick={pauseTask}>
              <PauseIcon />
            </RoundButton>
          )}
          <RoundButton
            name="Stop"
            look={`${round} bg-red-50 text-red-700 hover:bg-red-100 dark:bg-red-950 dark:text-red-300 dark:hover:bg-red-900`}
            onClick={stopTask}
          >
            <StopIcon />
          </RoundButton>
        </>
      ) : (
        <button
          type="submit"
          title="Play"
          aria-label="Play"
          disabled={!canSend}
          className={`${main} disabled:bg-neutral-200 disabled:text-neutral-500 dark:disabled:bg-neutral-700 dark:disabled:text-neutral-400`}
        >
          <PlayIcon />
        </button>
      )}
      <RoundButton name="Hide" look={`${quiet} size-8`} onClick={hidePanel}>
        <CloseIcon />
      </RoundButton>
    </form>
  );
}

const PULSE = "bg-teal-500 motion-safe:animate-pulse";
/** What the microphone is doing, in a word, and the dot that goes with it. */
const HEARING: Record<Voice["state"], [string, string] | null> = {
  off: null,
  starting: ["Starting", "bg-neutral-400"],
  listening: ["Listening", PULSE],
  hearing: ["Hearing you", "bg-teal-500"],
  understanding: ["Understanding", "bg-amber-500 motion-safe:animate-pulse"],
};

/**
 * What Sky-Dev is doing, in a word. A question comes first, also one about a
 * single step that was said while no task runs. Then a task: while one runs,
 * the microphone button shows that Sky-Dev listens. Then its own voice, which
 * it does not listen over.
 */
function State({ task, voice }: { task: Task; voice: Voice }) {
  let shown: [string, string] | null;
  if (task.question) shown = ["Needs you", "bg-amber-500"];
  else if (task.phase === "paused") shown = ["Paused", "bg-amber-500"];
  // It may stay like this for minutes, so nothing moves.
  else if (task.phase === "yourTurn") shown = ["Your turn", "bg-amber-500"];
  else if (task.away) shown = ["Waiting", "bg-amber-500"];
  else if (task.phase === "working") shown = ["Working", PULSE];
  else if (voice.speaking) shown = ["Speaking", "bg-indigo-500 motion-safe:animate-pulse"];
  else shown = HEARING[voice.state];
  return (
    // Always there, so that screen readers say the changes.
    <span role="status" className="shrink-0 empty:hidden">
      {shown && (
        <span className="flex items-center gap-1.5 rounded-full bg-neutral-100 py-1 pr-2.5 pl-2 text-xs font-medium dark:bg-neutral-800">
          <span className={`size-2 rounded-full ${shown[1]}`} />
          {shown[0]}
        </span>
      )}
    </span>
  );
}

/** How loud it is, from 0 to 1, while Sky-Dev listens. */
function useLevel(on: boolean) {
  const [level, setLevel] = useState(0);
  useEffect(() => {
    if (!on) return;
    const events = listen<number>("voice-level", ({ payload }) => {
      setLevel(payload);
    });
    return () => {
      void events.then((stop) => {
        stop();
      });
    };
  }, [on]);
  return on ? level : 0;
}

/** A quiet room is about 0.2 and a voice about 0.7. */
const ringSize = (level: number) => 0.6 + Math.min(1, Math.max(0, (level - 0.2) / 0.6)) * 0.5;

/** Turns listening on and off, and moves with the sound while it is on. */
function MicButton({ voice, disabled }: { voice: Voice; disabled: boolean }) {
  const on = voice.state !== "off";
  const level = useLevel(on);
  const name = on ? "Stop listening" : "Listen";
  const look = on ? `${round} text-teal-800 dark:text-teal-300` : quiet;
  return (
    <button
      type="button"
      title={name}
      aria-label={name}
      disabled={disabled}
      className={`${look} relative disabled:text-neutral-400 disabled:hover:bg-transparent dark:disabled:text-neutral-600`}
      onClick={() => void (on ? stopListening() : startListening())}
    >
      {on && (
        <span
          aria-hidden="true"
          className={`absolute inset-0 rounded-full transition-transform duration-100 ${voice.held ? "bg-teal-600/40 dark:bg-teal-400/40" : "bg-teal-600/20 dark:bg-teal-400/25"}`}
          style={{ transform: `scale(${ringSize(level).toFixed(2)})` }}
        />
      )}
      <span className="relative">
        <MicIcon />
      </span>
    </button>
  );
}

interface RoundButtonProps {
  name: string;
  look: string;
  onClick: () => Promise<unknown>;
  children: ReactNode;
}

function RoundButton({ name, look, onClick, children }: RoundButtonProps) {
  return (
    <button
      type="button"
      title={name}
      aria-label={name}
      className={look}
      onClick={() => void onClick()}
    >
      {children}
    </button>
  );
}
