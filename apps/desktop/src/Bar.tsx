import { useState, type ReactNode } from "react";

import { CloseIcon, PauseIcon, PlayIcon, SettingsIcon, StopIcon } from "./icons";
import { continueTask, hidePanel, openSettings, pauseTask, stopTask, type Task } from "./ipc";

interface Props {
  phase: Task["phase"];
  busy: boolean;
  /** Starts a task, or changes the one that is running. */
  onSend: (text: string) => Promise<void>;
}

/** Type, play, pause and stop. */
export function Bar({ phase, busy, onSend }: Props) {
  const [text, setText] = useState("");
  const running = phase === "working" || phase === "paused";
  const label = running ? "Change the task" : "What should Sky-Dev do?";
  const canSend = text.trim() !== "" && !busy;

  const send = () => {
    if (!canSend) return;
    setText("");
    void onSend(text);
  };

  return (
    <form
      className="flex items-center gap-1.5"
      onSubmit={(event) => {
        event.preventDefault();
        send();
      }}
    >
      <textarea
        aria-label={label}
        placeholder={label}
        rows={1}
        className="field-sizing-content max-h-24 min-h-9 min-w-0 flex-1 resize-none rounded-md bg-neutral-100 px-3 py-2 text-sm leading-5 placeholder:text-neutral-600 dark:bg-neutral-800 dark:placeholder:text-neutral-400"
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
        }}
      />
      {running ? (
        <>
          {text.trim() !== "" && (
            <button
              type="submit"
              className="h-9 shrink-0 rounded-md bg-teal-700 px-3 text-sm text-white hover:bg-teal-800"
            >
              Send
            </button>
          )}
          {phase === "paused" ? (
            <IconButton name="Play" main onClick={continueTask}>
              <PlayIcon />
            </IconButton>
          ) : (
            <IconButton name="Pause" main onClick={pauseTask}>
              <PauseIcon />
            </IconButton>
          )}
          <IconButton name="Stop" onClick={stopTask}>
            <StopIcon />
          </IconButton>
        </>
      ) : (
        <button
          type="submit"
          title="Play"
          aria-label="Play"
          disabled={!canSend}
          className="grid size-9 shrink-0 place-items-center rounded-md bg-teal-700 text-white hover:bg-teal-800 disabled:bg-neutral-200 disabled:text-neutral-500 dark:disabled:bg-neutral-700 dark:disabled:text-neutral-400"
        >
          <PlayIcon />
        </button>
      )}
      <WindowButtons />
    </form>
  );
}

export function WindowButtons() {
  return (
    <>
      <IconButton name="Settings" onClick={openSettings}>
        <SettingsIcon />
      </IconButton>
      <IconButton name="Hide" onClick={hidePanel}>
        <CloseIcon />
      </IconButton>
    </>
  );
}

interface IconButtonProps {
  name: string;
  main?: boolean;
  onClick: () => Promise<unknown>;
  children: ReactNode;
}

function IconButton({ name, main = false, onClick, children }: IconButtonProps) {
  const look = main
    ? "bg-teal-700 text-white hover:bg-teal-800"
    : "text-neutral-700 hover:bg-neutral-100 dark:text-neutral-300 dark:hover:bg-neutral-800";
  return (
    <button
      type="button"
      title={name}
      aria-label={name}
      className={`grid size-9 shrink-0 place-items-center rounded-md ${look}`}
      onClick={() => void onClick()}
    >
      {children}
    </button>
  );
}
