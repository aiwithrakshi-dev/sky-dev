import { useEffect, useRef, useState, type ReactNode } from "react";

import { CloseIcon, MarkIcon, PauseIcon, PlayIcon, SendIcon, StopIcon } from "./icons";
import { continueTask, hidePanel, pauseTask, stopTask, type Task } from "./ipc";

interface Props {
  task: Task;
  busy: boolean;
  /** Nothing can start yet, for example because no model is chosen. */
  blocked: boolean;
  optionsOpen: boolean;
  onOptions: () => void;
  /** Starts a task, or changes the one that is running. */
  onSend: (text: string) => Promise<void>;
}

const round = "grid size-10 shrink-0 place-items-center rounded-full transition-colors";
const main = `${round} bg-teal-700 text-white hover:bg-teal-800`;
const quiet = `${round} text-neutral-600 hover:bg-neutral-100 dark:text-neutral-300 dark:hover:bg-neutral-800`;

/** One line to type in, with play, pause and stop. */
export function Bar({ task, busy, blocked, optionsOpen, onOptions, onSend }: Props) {
  const [text, setText] = useState("");
  const box = useRef<HTMLTextAreaElement>(null);
  const running = task.phase === "working" || task.phase === "paused";
  const label = running ? "Change the task" : "What should Sky-Dev do?";
  const canSend = text.trim() !== "" && !busy && !blocked;

  // Opening the pill is for typing into it.
  useEffect(() => {
    const focus = () => box.current?.focus();
    focus();
    window.addEventListener("focus", focus);
    return () => {
      window.removeEventListener("focus", focus);
    };
  }, []);

  const send = () => {
    if (!canSend) return;
    setText("");
    void onSend(text);
  };

  return (
    <form
      className="flex min-h-14 items-center gap-1 rounded-[28px] border border-neutral-200 bg-white py-1.5 pr-2 pl-1 shadow-lg shadow-black/20 focus-within:border-teal-600 dark:border-neutral-700 dark:bg-neutral-900 dark:focus-within:border-teal-500"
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
      <State task={task} />
      <textarea
        ref={box}
        aria-label={label}
        placeholder={label}
        rows={1}
        className="field-sizing-content max-h-24 min-w-0 flex-1 resize-none bg-transparent px-2 py-2.5 text-[15px] leading-5 outline-none placeholder:text-neutral-500 dark:placeholder:text-neutral-400"
        value={text}
        onChange={(event) => {
          setText(event.target.value);
        }}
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
      {running ? (
        <>
          {text.trim() !== "" && (
            <button type="submit" title="Send" aria-label="Send" className={quiet}>
              <SendIcon />
            </button>
          )}
          {task.phase === "paused" ? (
            <RoundButton name="Play" look={main} onClick={continueTask}>
              <PlayIcon />
            </RoundButton>
          ) : (
            <RoundButton name="Pause" look={main} onClick={pauseTask}>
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

/** What Sky-Dev is doing, in one word. */
function State({ task }: { task: Task }) {
  let word: string;
  let dot: string;
  if (task.phase === "paused") [word, dot] = ["Paused", "bg-amber-500"];
  else if (task.phase !== "working") return null;
  else if (task.question) [word, dot] = ["Needs you", "bg-amber-500"];
  else [word, dot] = ["Working", "bg-teal-500 motion-safe:animate-pulse"];
  return (
    <span className="flex shrink-0 items-center gap-1.5 rounded-full bg-neutral-100 py-1 pr-2.5 pl-2 text-xs font-medium dark:bg-neutral-800">
      <span className={`size-2 rounded-full ${dot}`} />
      {word}
    </span>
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
