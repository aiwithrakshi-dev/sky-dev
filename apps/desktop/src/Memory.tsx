import { useCallback, useEffect, useId, useRef, useState } from "react";

import { forgetEverything, forgetLesson, getLessons, type Lesson } from "./ipc";
import { card, link, muted, quietButton, tick } from "./ui";
import { OutcomeText, useAction } from "./useAction";
import { useChoices } from "./useChoices";

const WHEN = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" });

/** What Sky-Dev has learned. The user sees all of it and can take away any of it. */
export function Memory() {
  const id = useId();
  const { choices, outcome: loading, save } = useChoices();
  const [lessons, setLessons] = useState<Lesson[] | null>(null);
  const [asking, setAsking] = useState(false);
  const { outcome, run } = useAction();
  const keepButton = useRef<HTMLButtonElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);

  const look = useCallback(async () => {
    setLessons(await getLessons());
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
  useEffect(() => {
    if (asking) keepButton.current?.focus();
  }, [asking]);

  const forget = (work: () => Promise<unknown>, said: string) => {
    setAsking(false);
    void run(async () => {
      await work();
      await look();
      return said;
    });
    // The button that was pressed goes away.
    heading.current?.focus();
  };

  return (
    <>
      <h1 className="text-xl font-semibold">Memory</h1>
      <OutcomeText outcome={loading} />
      {choices && (
        <section aria-label="Learning" className={`${card} mt-6 text-sm`}>
          <label className="flex items-start gap-3">
            <input
              type="checkbox"
              className={`mt-0.5 ${tick}`}
              aria-describedby={id}
              checked={choices.learns}
              onChange={(event) => {
                const learns = event.target.checked;
                void run(async () => {
                  await save({ learns });
                  return null;
                });
              }}
            />
            <span className="font-medium">Learn from our talks and tasks</span>
          </label>
          <p id={id} className={`mt-1 pl-7 ${muted}`}>
            Sky-Dev keeps what will help next time, such as names, how you like things done and what
            worked on this computer. For that it asks your Planner model once more after a task,
            which costs a little. The memory is only on this computer. What helps goes along with
            what you ask. It never changes when Sky-Dev asks you first.
          </p>
        </section>
      )}
      <section aria-labelledby={`${id}-list`} className="mt-8 text-sm">
        <div className="flex min-h-9 flex-wrap items-center justify-between gap-3">
          <h2 id={`${id}-list`} ref={heading} tabIndex={-1} className="text-base font-medium">
            What Sky-Dev has learned
          </h2>
          {asking ? (
            <div
              role="group"
              aria-labelledby={`${id}-ask`}
              className="flex flex-wrap items-center gap-2"
            >
              <p id={`${id}-ask`} className="mr-1">
                Forget all of it? This cannot be undone.
              </p>
              <button
                type="button"
                className={quietButton}
                onClick={() => {
                  forget(forgetEverything, "Everything is forgotten.");
                }}
              >
                Forget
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
            lessons !== null &&
            lessons.length > 0 && (
              <button
                type="button"
                className={quietButton}
                onClick={() => {
                  setAsking(true);
                }}
              >
                Forget everything
              </button>
            )
          )}
        </div>
        <OutcomeText outcome={outcome} />
        {lessons?.length === 0 && (
          <p className={`mt-3 ${muted}`}>
            Nothing yet. You can also say it: “Remember that my sister is called Anu.”
          </p>
        )}
        {lessons !== null && lessons.length > 0 && (
          <ul className="mt-3 divide-y divide-neutral-200 rounded-lg border border-neutral-200 dark:divide-neutral-700 dark:border-neutral-700">
            {lessons.map((lesson) => (
              <li key={lesson.id} className="flex items-baseline gap-3 px-4 py-3">
                <div className="min-w-0 flex-1">
                  <p id={`${id}-${lesson.id.toString()}`} className="wrap-break-word">
                    {lesson.text}
                  </p>
                  <p className={`mt-0.5 ${muted}`}>
                    {lesson.isWay ? "How it is done" : "About you"} ·{" "}
                    {WHEN.format(new Date(lesson.at * 1000))}
                  </p>
                </div>
                <button
                  type="button"
                  className={link}
                  aria-label={`Forget: ${lesson.text}`}
                  onClick={() => {
                    forget(() => forgetLesson(lesson.id), "Forgotten.");
                  }}
                >
                  Forget
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>
    </>
  );
}
