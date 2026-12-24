import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";

import { Composer } from "./Composer";
import { Consent } from "./Consent";
import { ModePicker } from "./ModePicker";
import { MODES } from "./modes";
import {
  agree,
  continueTask,
  getPanelStatus,
  openSettings,
  startTask,
  stopTask,
  tellTask,
  type Mode,
  type Task,
} from "./ipc";
import { QuestionCard } from "./QuestionCard";
import { bad, button, muted, quietButton } from "./ui";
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

  const refresh = useCallback(async () => {
    const { task, mode, ...setup } = await getPanelStatus();
    setSetup(setup);
    // Keeps what the user has just picked, unless it was switched off.
    setMode((picked) => (picked === "control" && !setup.controlAllowed ? null : picked) ?? mode);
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

  const running = task?.phase === "working" || task?.phase === "paused";
  const ready = setup !== null && setup.missing === null && setup.consentFor.length === 0;
  return (
    <main className="flex h-screen flex-col">
      <h1 className="sr-only">Ask Sky-Dev</h1>
      {setup?.missing != null && !running && (
        <section className="p-4 text-sm">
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
        <>
          <Progress task={task} />
          <div className="shrink-0 space-y-3 border-t border-neutral-200 p-3 dark:border-neutral-700">
            {task.question && <QuestionCard key={task.question.id} question={task.question} />}
            {running && (
              <div className="flex items-center justify-between gap-3 text-sm">
                <p role="status" className={muted}>
                  {task.phase === "paused"
                    ? task.mode === "preview"
                      ? "Paused while you use the computer."
                      : "Paused. Press Continue when you are done."
                    : task.question
                      ? "Waiting for you."
                      : task.activity}
                </p>
                <div className="flex gap-2">
                  {task.phase === "paused" && (
                    <button
                      type="button"
                      className={quietButton}
                      onClick={() => void continueTask()}
                    >
                      Continue
                    </button>
                  )}
                  <button type="button" className={quietButton} onClick={() => void stopTask()}>
                    Stop
                  </button>
                </div>
              </div>
            )}
            {!running && (
              <ModePicker
                mode={mode}
                controlAllowed={setup?.controlAllowed ?? false}
                onChange={setMode}
              />
            )}
            {!task.question && (
              <Composer
                label={running ? "Change the task" : "What should Sky-Dev do?"}
                action={running ? "Send" : "Start"}
                busy={busy}
                onSend={(text) =>
                  run(async () => {
                    await (running ? tellTask(text) : startTask(text, mode));
                    return null;
                  })
                }
              />
            )}
          </div>
        </>
      )}
      <div className="px-3 pb-3 empty:hidden">
        <OutcomeText outcome={outcome} />
      </div>
    </main>
  );
}

function Progress({ task }: { task: Task }) {
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (list.current) list.current.scrollTop = list.current.scrollHeight;
  }, [task.steps.length, task.result]);

  return (
    <div ref={list} className="min-h-0 flex-1 overflow-y-auto p-4 text-sm">
      {task.request ? (
        <>
          <p className={muted}>{MODES.find(({ id }) => id === task.mode)?.name}</p>
          <p className="mt-1 font-medium wrap-break-word">{task.request}</p>
        </>
      ) : (
        <p className={muted}>Say what you want done, in your own words.</p>
      )}
      {task.warning && (
        <p role="alert" className="mt-3">
          {task.warning}
        </p>
      )}
      <ol aria-label="Steps" aria-live="polite" className="mt-3 space-y-3">
        {task.steps.map((step, index) => (
          // A step never changes or moves once it is in the list.
          <li key={index} className="flex gap-3">
            <span className={`w-5 shrink-0 text-right tabular-nums ${muted}`}>{step.number}</span>
            <div className="min-w-0 wrap-break-word">
              <p>{step.description}</p>
              <p className={muted}>{step.purpose}</p>
              {step.caution && (
                <p className="mt-1 text-amber-800 dark:text-amber-300">{step.caution}</p>
              )}
            </div>
          </li>
        ))}
      </ol>
      {task.result && (
        <div role="status" className="mt-4">
          <p className={`wrap-break-word whitespace-pre-wrap ${task.result.worked ? "" : bad}`}>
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
