import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";

import { Allow } from "./Allow";
import { Bar } from "./Bar";
import { GuideStep, StepAloud } from "./GuideStep";
import {
  agree,
  clearMarks,
  fitPanel,
  getPanelStatus,
  openSettings,
  saveMode,
  startTask,
  tellTask,
  type Caution,
  type KnownApp,
  type Mode,
  type Task,
  type Voice,
} from "./ipc";
import { Listening } from "./Listening";
import { ModePicker } from "./ModePicker";
import { MODES } from "./modes";
import { QuestionCard } from "./QuestionCard";
import { SystemPermissions } from "./SystemPermissions";
import { isRunning, wordsOf } from "./task";
import { bad, button, link, muted, quietButton, sheet } from "./ui";
import { UpdateNotice } from "./UpdateNotice";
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
  /** Private mode: Sky-Dev sees nothing else. */
  onlyApp: KnownApp | null;
  /** The newer version that there is to offer. */
  update: string | null;
}

/** Whether the keyboard is in this window. */
function useKeyboard() {
  const [here, setHere] = useState(() => document.hasFocus());
  useEffect(() => {
    const came = () => {
      setHere(true);
    };
    const went = () => {
      setHere(false);
    };
    window.addEventListener("focus", came);
    window.addEventListener("blur", went);
    return () => {
      window.removeEventListener("focus", came);
      window.removeEventListener("blur", went);
    };
  }, []);
  return here;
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
  /** The user has put the finished task away. */
  const [putAway, setPutAway] = useState(false);
  /** The user has chosen the update in the menu of the icon. */
  const [asked, setAsked] = useState(false);
  const { busy, outcome, run } = useAction();
  const hasKeyboard = useKeyboard();
  const allowedBefore = useRef<boolean | null>(null);
  const pill = useRef<HTMLDivElement>(null);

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
      listen("update-asked", () => {
        void run(async () => {
          await load();
          setAsked(true);
          return null;
        });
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
  const measure = useCallback((page: HTMLDivElement) => {
    const observer = new ResizeObserver(() => void fitPanel(page.offsetHeight));
    observer.observe(page);
    return () => {
      observer.disconnect();
    };
  }, []);

  const running = task !== null && isRunning(task);
  // A task that starts by voice puts the options away, as one that is typed
  // does. While it works they can be opened again.
  if (running !== wasRunning) {
    setWasRunning(running);
    if (running) {
      setOptions(false);
      setPutAway(false);
    }
  }

  const start = async (text: string) => {
    setOptions(false);
    await startTask(text, mode);
    return null;
  };
  if (!setup || !task || !voice) return <main />;
  const send = (text: string) =>
    run(async () => {
      if (running) await tellTask(text);
      else if (!setup.allowed) setPending(text);
      else return await start(text);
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

  // The step stands beside what it is about. While the user works in their app,
  // the bar covers as little of it as it can.
  const folded = running && task.mode === "guide" && !hasKeyboard && task.warning === null;

  // An update can wait until there is no other card, so that it pushes none away.
  const others = [setup.missing, task.question, voice.problem, voice.heard, voice.note, outcome];
  const canOffer =
    setup.allowed &&
    !running &&
    !options &&
    (task.phase === "idle" || putAway) &&
    others.every((card) => card === null);
  // Until it is put off or gone.
  if (asked && setup.update === null) setAsked(false);

  // At the bottom of a display the cards are above the pill, which stays where
  // it is. For the keyboard and for screen readers it still comes first.
  return (
    // With very large text, a small display may be too low for all of it. Then the
    // cards scroll, and the pill with Stop stays. A scroll bar would flicker
    // whenever the window grows, which is a moment after the page.
    <main
      className={`flex h-screen overflow-y-auto text-sm [scrollbar-width:none] ${task.below ? "flex-col-reverse" : "flex-col"}`}
    >
      <div
        ref={measure}
        className={`flex shrink-0 px-3 pt-1 pb-3 ${task.below ? "flex-col-reverse" : "flex-col"}`}
      >
        <h1 className="sr-only">Ask Sky-Dev</h1>
        <div ref={pill} className={`sticky z-10 ${task.below ? "bottom-0" : "top-0"}`}>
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
        </div>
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
                {setup.onlyApp && <p>Private mode: Sky-Dev only sees {setup.onlyApp.name}.</p>}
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
        {setup.allowed && !running && (
          <div className="peer">
            <SystemPermissions />
          </div>
        )}
        {task.question && (
          <div className={sheet}>
            <QuestionCard
              key={task.question.id}
              question={task.question}
              held={task.phase === "paused"}
              below={task.below}
            />
          </div>
        )}
        {task.mode === "guide" && <StepAloud task={task} />}
        {task.phase !== "idle" && !putAway && !folded && (
          <Progress
            task={task}
            onPutAway={() => {
              setPutAway(true);
              // What the answer was about goes with it.
              if (task.marks) void clearMarks();
            }}
            onTryAgain={() => void run(() => start(task.wish))}
          />
        )}
        {outcome && (
          <div className={`${sheet} pt-1`}>
            <OutcomeText outcome={outcome} />
          </div>
        )}
        {/* Only its own card knows whether a Mac still has to allow something. */}
        <div className={asked ? undefined : "peer-not-empty:hidden"}>
          <UpdateNotice
            version={canOffer || asked ? setup.update : null}
            onPress={() => pill.current?.querySelector("textarea")?.focus()}
            onChange={load}
          />
        </div>
      </div>
    </main>
  );
}

function status(task: Task) {
  if (task.phase === "yourTurn") {
    return "Do this step yourself. Sky-Dev sees when it is done, and shows the next one.";
  }
  if (task.phase === "paused") {
    return task.continuesAlone
      ? "Paused while you use the computer."
      : "Paused. Press Play to go on.";
  }
  return task.question ? "Waiting for you." : task.activity;
}

interface ProgressProps {
  task: Task;
  onPutAway: () => void;
  onTryAgain: () => void;
}

function Progress({ task, onPutAway, onTryAgain }: ProgressProps) {
  const list = useRef<HTMLOListElement>(null);
  const [picked, setPicked] = useState<boolean | null>(null);
  // In a preview, the steps are what it is about.
  const open = picked ?? task.mode === "preview";
  const latest = task.steps.at(-1);
  const guides = task.mode === "guide" && isRunning(task);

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
        {task.result && !task.result.worked && (
          <button type="button" className={link} onClick={onTryAgain}>
            Try again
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
      {guides && <GuideStep task={task} />}
      {!open && latest && !task.result && !guides && (
        <p className="mt-1 truncate">{latest.deed ? latest.description : wordsOf(latest)}</p>
      )}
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
              <span className={`w-5 shrink-0 text-right tabular-nums ${muted}`}>
                {step.deed && step.number}
              </span>
              <div className="min-w-0 wrap-break-word">
                {/* An explanation has no words but its own. */}
                <p>{step.deed ? step.description : wordsOf(step)}</p>
                {step.deed && <p className={muted}>{step.purpose}</p>}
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
