import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";

import { Bar, WindowButtons } from "./Bar";
import { Consent } from "./Consent";
import {
  agree,
  fitPanel,
  getPanelStatus,
  openSettings,
  startTask,
  tellTask,
  type Mode,
  type Task,
} from "./ipc";
import { ModePicker } from "./ModePicker";
import { QuestionCard } from "./QuestionCard";
import { bad, button, muted } from "./ui";
import { OutcomeText, useAction } from "./useAction";

interface Setup {
  missing: string | null;
  consentFor: string[];
  controlAllowed: boolean;
}

export function Panel() {
  const [setup, setSetup] = useState<Setup | null>(null);
  const [task, setTask] = useState<Task | null>(null);
  const [mode, setMode] = useState<Mode | null>(null);
  const { busy, outcome, run } = useAction();
  const page = useRef<HTMLElement>(null);
  const allowedBefore = useRef<boolean | null>(null);

  const refresh = useCallback(async () => {
    const { task, mode: saved, ...setup } = await getPanelStatus();
    setSetup(setup);
    // Follows a change in the settings, and otherwise keeps what was picked.
    if (allowedBefore.current !== setup.controlAllowed) setMode(saved);
    allowedBefore.current = setup.controlAllowed;
    // An event may have brought a newer one in the meantime.
    setTask((newer) => newer ?? task);
    return null;
  }, []);

  useEffect(() => {
    const events = listen<Task>("task", ({ payload }) => {
      setTask(payload);
    });
    // The user may come back from the settings.
    const look = () => void run(refresh);
    look();
    window.addEventListener("focus", look);
    return () => {
      window.removeEventListener("focus", look);
      void events.then((stop) => {
        stop();
      });
    };
  }, [run, refresh]);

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
  const ready = setup !== null && setup.missing === null && setup.consentFor.length === 0;
  return (
    <main ref={page} className="border border-neutral-300 dark:border-neutral-700">
      <h1 className="sr-only">Ask Sky-Dev</h1>
      <div data-tauri-drag-region className="flex h-4 cursor-grab items-center justify-center">
        <span className="pointer-events-none h-1 w-10 rounded-full bg-neutral-300 dark:bg-neutral-600" />
      </div>
      {setup && !ready && !running && (
        <div className="float-right flex gap-1.5 pr-3">
          <WindowButtons />
        </div>
      )}
      {setup?.missing != null && !running && (
        <section className="px-4 pb-4 text-sm">
          <h2 className="font-medium">Set up Sky-Dev first</h2>
          <p className={`mt-1 ${muted}`}>{setup.missing}</p>
          <button type="button" className={`${button} mt-3`} onClick={() => void openSettings()}>
            Open Settings
          </button>
        </section>
      )}
      {setup && setup.consentFor.length > 0 && !running && (
        <Consent
          receivers={setup.consentFor}
          busy={busy}
          onAgree={() =>
            void run(async () => {
              await agree();
              return refresh();
            })
          }
        />
      )}
      {(ready || running) && task && mode && (
        <div className="space-y-2.5 px-3 pb-3">
          <Bar
            phase={task.phase}
            busy={busy}
            onSend={(text) =>
              run(async () => {
                await (running ? tellTask(text) : startTask(text, mode));
                return null;
              })
            }
          />
          {!running && (
            <ModePicker
              mode={mode}
              controlAllowed={setup?.controlAllowed ?? false}
              onChange={setMode}
            />
          )}
          {task.question && <QuestionCard key={task.question.id} question={task.question} />}
          {task.phase !== "idle" && <Progress task={task} />}
        </div>
      )}
      <div className="px-3 pb-3 empty:hidden">
        <OutcomeText outcome={outcome} />
      </div>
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

function Progress({ task }: { task: Task }) {
  const list = useRef<HTMLOListElement>(null);
  const [picked, setPicked] = useState<boolean | null>(null);
  // In a preview, the steps are what it is about.
  const open = picked ?? task.mode === "preview";
  const latest = task.steps.at(-1);

  useEffect(() => {
    if (list.current) list.current.scrollTop = list.current.scrollHeight;
  }, [task.steps.length, open]);

  return (
    <div className="text-sm">
      <div className="flex items-baseline justify-between gap-3">
        <p className="min-w-0 truncate font-medium" title={task.request}>
          {task.request}
        </p>
        {task.steps.length > 0 && (
          <button
            type="button"
            aria-expanded={open}
            className={`shrink-0 underline ${muted}`}
            onClick={() => {
              setPicked(!open);
            }}
          >
            {open ? "Hide steps" : `Show steps (${task.steps.length.toString()})`}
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
    </div>
  );
}
