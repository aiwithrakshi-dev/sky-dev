import { useCallback, useEffect, useId, useRef, useState } from "react";

import { cost } from "./cost";
import { getHistory, openPictures, wipeHistory, type Choices, type PastTask } from "./ipc";
import { MODES } from "./modes";
import { bad, card, good, link, muted, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";
import { useChoices, type Save } from "./useChoices";

/** The way the user's own system writes a date. */
const WHEN = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

export function History() {
  const { choices, outcome, save } = useChoices();
  return (
    <>
      <h1 className="text-xl font-semibold">History</h1>
      <OutcomeText outcome={outcome} />
      {choices && (
        <>
          <Kept choices={choices} save={save} />
          <Tasks keeps={choices.keepsHistory} />
        </>
      )}
    </>
  );
}

/** What stays on this computer when a task has ended. */
function Kept({ choices, save }: { choices: Choices; save: Save }) {
  const id = useId();
  const { outcome, run } = useAction();
  const set = (change: Partial<Choices>) =>
    void run(async () => {
      await save(change);
      return null;
    });

  return (
    <section aria-label="What is kept" className={`${card} mt-6 text-sm`}>
      <label className="flex items-start gap-3">
        <input
          type="checkbox"
          className="mt-1 accent-teal-700"
          aria-describedby={`${id}-history`}
          checked={choices.keepsHistory}
          onChange={(event) => {
            set({ keepsHistory: event.target.checked });
          }}
        />
        <span className="font-medium">Keep a history of my tasks</span>
      </label>
      <p id={`${id}-history`} className={`mt-1 pl-7 ${muted}`}>
        It is only on this computer: what you asked, the steps, how it ended and what it cost.
      </p>
      <label className="mt-4 flex items-start gap-3">
        <input
          type="checkbox"
          className="mt-1 accent-teal-700"
          aria-describedby={`${id}-pictures`}
          checked={choices.keepsPictures}
          onChange={(event) => {
            set({ keepsPictures: event.target.checked });
          }}
        />
        <span className="font-medium">Keep the pictures of each task, to find mistakes</span>
      </label>
      <p id={`${id}-pictures`} className={`mt-1 pl-7 ${muted}`}>
        They show what was on your screen. They stay on this computer and take up space, until you
        delete them together with the history.
      </p>
      {choices.keepsPictures && (
        <button
          type="button"
          className={`${quietButton} mt-2 ml-7`}
          onClick={() =>
            void run(async () => {
              await openPictures();
              return null;
            })
          }
        >
          Open the folder
        </button>
      )}
      <OutcomeText outcome={outcome} />
    </section>
  );
}

function Tasks({ keeps }: { keeps: boolean }) {
  const heading = useId();
  const question = useId();
  const [tasks, setTasks] = useState<PastTask[] | null>(null);
  const { outcome, run } = useAction();
  const [asking, setAsking] = useState(false);
  const wasAsking = useRef(false);
  const keepButton = useRef<HTMLButtonElement>(null);
  const deleteButton = useRef<HTMLButtonElement>(null);

  const look = useCallback(async () => {
    setTasks(await getHistory());
    return null;
  }, []);
  useEffect(() => {
    const load = () => void run(look);
    load();
    window.addEventListener("focus", load);
    return () => {
      window.removeEventListener("focus", load);
    };
  }, [run, look]);

  // The button that was pressed makes room for the others, and comes back.
  useEffect(() => {
    if (asking) keepButton.current?.focus();
    else if (wasAsking.current) deleteButton.current?.focus();
    wasAsking.current = asking;
  }, [asking]);

  const wipe = () => {
    setAsking(false);
    void run(async () => {
      await wipeHistory();
      await look();
      return "The history is gone.";
    });
  };

  return (
    <section aria-labelledby={heading} className="mt-8 text-sm">
      <div className="flex min-h-9 flex-wrap items-center justify-between gap-3">
        <h2 id={heading} className="text-base font-medium">
          Your tasks
        </h2>
        {asking ? (
          <div
            role="group"
            aria-labelledby={question}
            className="flex flex-wrap items-center gap-2"
          >
            <p id={question} className="mr-1">
              Delete all of it? This cannot be undone.
            </p>
            <button type="button" className={quietButton} onClick={wipe}>
              Delete
            </button>
            <button
              ref={keepButton}
              type="button"
              className={quietButton}
              onClick={() => {
                setAsking(false);
              }}
            >
              Keep
            </button>
          </div>
        ) : (
          <button
            ref={deleteButton}
            type="button"
            className={quietButton}
            onClick={() => {
              setAsking(true);
            }}
          >
            Delete the history
          </button>
        )}
      </div>
      <OutcomeText outcome={outcome} />
      {tasks?.length === 0 && (
        <p className={`mt-3 ${muted}`}>
          {keeps
            ? "There are no tasks yet. Each task appears here when it ends."
            : "There are no tasks. Sky-Dev does not keep a history now."}
        </p>
      )}
      {tasks && tasks.length > 0 && (
        <ul className="mt-3 divide-y divide-neutral-200 rounded-lg border border-neutral-200 dark:divide-neutral-700 dark:border-neutral-700">
          {tasks.map((task) => (
            <Row key={task.id} task={task} />
          ))}
        </ul>
      )}
    </section>
  );
}

/** What was typed or answered may be a whole letter. */
const inFull = "max-h-40 overflow-y-auto wrap-break-word whitespace-pre-wrap";

function Row({ task }: { task: PastTask }) {
  const name = useId();
  const action = useId();
  const [open, setOpen] = useState(false);
  const began = new Date(task.at * 1000);

  return (
    <li className="px-4 py-3">
      <div className="flex items-baseline gap-3">
        <p id={name} className={`min-w-0 flex-1 font-medium ${inFull}`}>
          {task.request}
        </p>
        {task.steps.length > 0 && (
          <button
            id={action}
            type="button"
            aria-expanded={open}
            // Every task has this button, so its name says which one it is about.
            aria-labelledby={`${action} ${name}`}
            className={link}
            onClick={() => {
              setOpen(!open);
            }}
          >
            {open ? "Hide steps" : `Show steps (${task.steps.length.toString()})`}
          </button>
        )}
      </div>
      <p className={`mt-0.5 ${muted}`}>
        <time dateTime={began.toISOString()}>{WHEN.format(began)}</time>
        {` · ${MODES.find(({ id }) => id === task.mode)?.name ?? ""} · Cost: ${cost(task.cost)}`}
      </p>
      {task.worked === null ? (
        <p className="mt-1">Sky-Dev was closed before it ended.</p>
      ) : (
        <div className={`mt-1 ${inFull}`}>
          <span className={task.worked ? good : bad}>
            {task.worked ? "✓ Finished" : "Not finished"}
          </span>
          {task.outcome && ` – ${task.outcome}`}
        </div>
      )}
      {open && (
        <ol
          aria-label="Steps"
          className="mt-2 max-h-56 list-decimal space-y-1 overflow-y-auto pl-7"
        >
          {task.steps.map((step, index) => (
            // They never change.
            <li key={index} className="wrap-break-word">
              {step}
            </li>
          ))}
        </ol>
      )}
    </li>
  );
}
