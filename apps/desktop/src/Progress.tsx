import { useEffect, useRef, useState } from "react";

import { GuideStep, GuideTurn } from "./GuideStep";
import type { Task, Voice } from "./ipc";
import { isRunning, whyPaused, wordsOf } from "./task";
import { Sheet, type State } from "./Sheet";
import { bad, inFull, link, muted } from "./ui";

function status(task: Task, voice: Voice) {
  if (task.phase === "yourTurn") {
    return "Do this step yourself. Sky-Dev sees when it is done, and shows the next one.";
  }
  if (task.phase === "paused") return whyPaused(task, voice);
  return task.question ? "Waiting for you." : task.activity;
}

interface Props {
  /** A guide or a preview. */
  task: Task;
  state: State;
  voice: Voice;
  /**
   * The step stands beside what it is about. While the user works in their app,
   * the card covers as little of it as it can.
   */
  folded: boolean;
  /** The pointer has come, or has left. */
  onTouch: (isTouched: boolean) => void;
  onPutAway: () => void;
  onTryAgain: () => void;
}

/** A guide or a preview, with its steps. */
export function Progress({ task, state, voice, folded, onTouch, onPutAway, onTryAgain }: Props) {
  const list = useRef<HTMLOListElement>(null);
  const [picked, setPicked] = useState<boolean | null>(null);
  // In a preview, the steps are what it is about.
  const open = !folded && (picked ?? task.mode === "preview");
  const latest = task.steps.at(-1);
  const guides = task.mode === "guide" && isRunning(task);

  useEffect(() => {
    if (list.current) list.current.scrollTop = list.current.scrollHeight;
  }, [task.steps.length, open]);

  return (
    // The button for the user's turn is as far from the edge in both.
    <Sheet
      state={state}
      aside={latest?.deed ? `Step ${latest.number.toString()}` : undefined}
      aria-label="Task"
      onPointerEnter={() => {
        onTouch(true);
      }}
      onPointerLeave={() => {
        onTouch(false);
      }}
    >
      {!folded && (
        <div className="flex items-baseline gap-2">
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
      )}
      {task.warning && (
        <p role="alert" className="mt-1">
          {task.warning}
        </p>
      )}
      {!folded && (
        <p role="status" className={`mt-1 empty:hidden ${muted}`}>
          {task.result ? null : status(task, voice)}
        </p>
      )}
      {guides && !folded && <GuideStep task={task} />}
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
                {step.caution && <p className="text-amber-ink">{step.caution}</p>}
              </div>
            </li>
          ))}
        </ol>
      )}
      {guides && <GuideTurn task={task} />}
      {/* Always there, so that screen readers say how it ended. */}
      <div role="status">
        {task.result && (
          <div className="mt-2">
            <p className={`max-h-40 ${inFull} ${task.result.worked ? "" : bad}`}>
              {task.result.text}
            </p>
            {task.mode === "preview" && (
              <p className={`mt-1 ${muted}`}>This was a preview. Nothing was changed.</p>
            )}
          </div>
        )}
      </div>
    </Sheet>
  );
}
