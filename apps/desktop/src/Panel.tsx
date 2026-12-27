import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";

import { Allow } from "./Allow";
import { Bar } from "./Bar";
import {
  agree,
  fitPanel,
  getPanelStatus,
  openSettings,
  saveMode,
  startTask,
  tellTask,
  type Caution,
  type Mode,
  type Task,
  type Voice,
} from "./ipc";
import { Listening } from "./Listening";
import { ModePicker } from "./ModePicker";
import { MODES } from "./modes";
import { QuestionCard } from "./QuestionCard";
import { SystemPermissions } from "./SystemPermissions";
import { bad, button, muted, quietButton, sheet } from "./ui";
import { OutcomeText, useAction } from "./useAction";

interface Setup {
  missing: string | null;
  receivers: string[];
  /** Which provider gets what the user says, if it is one. */
  speech: string | null;
  /** This computer turns speech into text by itself. */
  speechHere: boolean;
  /** The keys that are held down to talk. */
  shortcut: string;
  allowed: boolean;
  caution: Caution;
}

export function Panel() {
  const [setup, setSetup] = useState<Setup | null>(null);
  const [task, setTask] = useState<Task | null>(null);
  const [voice, setVoice] = useState<Voice | null>(null);
  const [mode, setMode] = useState<Mode>("preview");
  const [options, setOptions] = useState(false);
  const [wasRunning, setWasRunning] = useState(false);
  /** Typed before Sky-Dev was allowed to do anything. */
  const [pending, setPending] = useState<string | null>(null);
  /** The finished task that the user has put away. */
  const [putAway, setPutAway] = useState<Task | null>(null);
  const { busy, outcome, run } = useAction();
  const page = useRef<HTMLElement>(null);
  const allowedBefore = useRef<boolean | null>(null);

  const load = useCallback(async () => {
    const { task, voice, mode: saved, ...setup } = await getPanelStatus();
    setSetup(setup);
    // Follows a change in the settings, and otherwise keeps what was picked.
    if (allowedBefore.current !== setup.allowed) setMode(saved);
    allowedBefore.current = setup.allowed;
    // An event may have brought a newer one in the meantime.
    setTask((newer) => newer ?? task);
    setVoice((newer) => newer ?? voice);
    return saved;
  }, []);

  useEffect(() => {
    const events = [
      listen<Task>("task", ({ payload }) => {
        setTask(payload);
      }),
      listen<Voice>("voice", ({ payload }) => {
        setVoice(payload);
      }),
    ];
    // The user may come back from the settings.
    const look = () =>
      void run(async () => {
        await load();
        return null;
      });
    look();
    window.addEventListener("focus", look);
    return () => {
      window.removeEventListener("focus", look);
      for (const event of events) {
        void event.then((stop) => {
          stop();
        });
      }
    };
  }, [run, load]);

  // The window is as high as what it shows.
  useEffect(() => {
    if (!page.current) return;
    const element = page.current;
    const observer = new ResizeObserver(() => void fitPanel(element.offsetHeight));
    observer.observe(element);
    return () => {
      observer.disconnect();
    };
  }, []);

  const running = task?.phase === "working" || task?.phase === "paused";
  // A task that starts by voice puts the options away, as one that is typed
  // does. While it works they can be opened again.
  if (running !== wasRunning) {
    setWasRunning(running);
    if (running) setOptions(false);
  }

  if (!setup || !task || !voice) return <main ref={page} />;
  const send = (text: string) =>
    run(async () => {
      if (running) await tellTask(text);
      else if (!setup.allowed) setPending(text);
      else {
        setOptions(false);
        await startTask(text, mode);
      }
      return null;
    });
  const allow = () =>
    void run(async () => {
      await agree();
      const saved = await load();
      if (pending !== null) {
        setPending(null);
        await startTask(pending, saved);
      }
      return null;
    });

  return (
    <main ref={page} className="p-3 text-sm">
      <h1 className="sr-only">Ask Sky-Dev</h1>
      <Bar
        task={task}
        voice={voice}
        busy={busy}
        blocked={setup.missing !== null}
        canListen={setup.missing === null && setup.allowed}
        optionsOpen={options}
        onOptions={() => {
          setOptions(!options);
        }}
        onSend={send}
      />
      {setup.missing !== null && !running && (
        <section aria-labelledby="set-up" className={sheet}>
          <h2 id="set-up" className="font-medium">
            Set up Sky-Dev first
          </h2>
          <p className={`mt-1 ${muted}`}>{setup.missing}</p>
          <button type="button" className={`${button} mt-3`} onClick={() => void openSettings()}>
            Open Settings
          </button>
        </section>
      )}
      {setup.missing === null && !setup.allowed && !running && (
        <div className={sheet}>
          <Allow
            receivers={setup.receivers}
            speech={setup.speech}
            speechHere={setup.speechHere}
            caution={setup.caution}
            pending={pending}
            busy={busy}
            onAllow={allow}
          />
        </div>
      )}
      {options && (
        <section aria-label="Options" className={sheet}>
          {setup.allowed && (
            <ModePicker
              mode={mode}
              disabled={running}
              onChange={(mode) => {
                setMode(mode);
                // For a task that is spoken. One that is typed says its mode
                // itself, so nothing depends on this having worked.
                void saveMode(mode).catch(() => undefined);
              }}
            />
          )}
          <div className="mt-3 flex items-center justify-between gap-3 first:mt-0">
            <div className={muted}>
              <p>Pressing Esc twice stops Sky-Dev, in any app.</p>
              {(setup.speechHere || setup.speech !== null) && (
                <p>Hold {setup.shortcut} while you speak to talk to it, in any app.</p>
              )}
            </div>
            <button type="button" className={quietButton} onClick={() => void openSettings()}>
              Settings
            </button>
          </div>
        </section>
      )}
      <Listening
        voice={voice}
        allowed={setup.allowed}
        speech={setup.speech}
        speechHere={setup.speechHere}
      />
      {setup.allowed && !running && <SystemPermissions />}
      {task.question && (
        <div className={sheet}>
          <QuestionCard key={task.question.id} question={task.question} />
        </div>
      )}
      {task.phase !== "idle" && task !== putAway && (
        <Progress
          task={task}
          onPutAway={() => {
            setPutAway(task);
          }}
        />
      )}
      {outcome && (
        <div className={`${sheet} pt-1`}>
          <OutcomeText outcome={outcome} />
        </div>
      )}
    </main>
  );
}

function status(task: Task) {
  if (task.phase === "paused") {
    return task.continuesAlone
      ? "Paused while you use the computer."
      : "Paused. Press Play to go on.";
  }
  return task.question ? "Waiting for you." : task.activity;
}

function Progress({ task, onPutAway }: { task: Task; onPutAway: () => void }) {
  const list = useRef<HTMLOListElement>(null);
  const [picked, setPicked] = useState<boolean | null>(null);
  // In a preview, the steps are what it is about.
  const open = picked ?? task.mode === "preview";
  const latest = task.steps.at(-1);
  const link = `shrink-0 underline ${muted}`;

  useEffect(() => {
    if (list.current) list.current.scrollTop = list.current.scrollHeight;
  }, [task.steps.length, open]);

  return (
    <section aria-label="Task" className={sheet}>
      <div className="flex items-baseline gap-2">
        {task.mode !== "control" && (
          <span className="shrink-0 rounded-full bg-neutral-100 px-2 py-0.5 text-xs dark:bg-neutral-800">
            {MODES.find(({ id }) => id === task.mode)?.name}
          </span>
        )}
        <p className="min-w-0 flex-1 truncate font-medium" title={task.request}>
          {task.request}
        </p>
        {task.steps.length > 0 && (
          <button
            type="button"
            aria-expanded={open}
            className={link}
            onClick={() => {
              setPicked(!open);
            }}
          >
            {open ? "Hide steps" : `Show steps (${task.steps.length.toString()})`}
          </button>
        )}
        {task.result && (
          <button type="button" className={link} onClick={onPutAway}>
            Clear
          </button>
        )}
      </div>
      {task.warning && (
        <p role="alert" className="mt-1">
          {task.warning}
        </p>
      )}
      <p role="status" className={`mt-1 empty:hidden ${muted}`}>
        {task.result ? null : status(task)}
      </p>
      {!open && latest && !task.result && <p className="mt-1 truncate">{latest.description}</p>}
      {open && task.steps.length > 0 && (
        <ol
          ref={list}
          aria-label="Steps"
          aria-live="polite"
          className="mt-2 max-h-56 space-y-2 overflow-y-auto"
        >
          {task.steps.map((step, index) => (
            // A step never changes or moves once it is in the list.
            <li key={index} className="flex gap-3">
              <span className={`w-5 shrink-0 text-right tabular-nums ${muted}`}>{step.number}</span>
              <div className="min-w-0 wrap-break-word">
                <p>{step.description}</p>
                <p className={muted}>{step.purpose}</p>
                {step.caution && (
                  <p className="text-amber-800 dark:text-amber-300">{step.caution}</p>
                )}
              </div>
            </li>
          ))}
        </ol>
      )}
      {task.result && (
        <div role="status" className="mt-2">
          <p
            className={`max-h-40 overflow-y-auto wrap-break-word whitespace-pre-wrap ${task.result.worked ? "" : bad}`}
          >
            {task.result.text}
          </p>
          {task.mode === "preview" && (
            <p className={`mt-1 ${muted}`}>This was a preview. Nothing was changed.</p>
          )}
        </div>
      )}
    </section>
  );
}
