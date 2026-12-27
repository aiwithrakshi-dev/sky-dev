import { Layers } from "lucide-react";
import { useCallback, useEffect, useId, useRef, useState } from "react";

import { ChoiceSwitch } from "./General";
import { forgetEverything, forgetLesson, getLessons, type Lesson } from "./ipc";
import { Chip, Page, Section, Tile } from "./kit";
import { dangerButton, ghostButton, muted, quietButton, rows } from "./ui";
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
    <Page title="Memory" about="What Sky-Dev has learned from you. All of it is on this computer.">
      <OutcomeText outcome={loading} />
      <Section label="Learning">
        <ChoiceSwitch
          option="learns"
          label="Learn from our talks and tasks"
          about="Sky-Dev keeps what will help next time, such as names, how you like things done and what worked on this computer. For that it asks your Planner model once more after a task, which costs a little. What helps goes along with what you ask. It never changes when Sky-Dev asks you first."
          choices={choices}
          save={save}
        />
      </Section>
      <Section
        title="What Sky-Dev has learned"
        headingRef={heading}
        action={
          asking ? (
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
                className={dangerButton}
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
          )
        }
      >
        <OutcomeText outcome={outcome} />
        {lessons?.length === 0 && (
          <div className="flex flex-col items-center gap-3 py-10 text-center">
            <Tile hue="violet" icon={Layers} />
            <p className="text-lg font-medium">Nothing yet</p>
            <p className="text-soft">
              You can also say it: “Remember that my sister is called Anu.”
            </p>
          </div>
        )}
        {lessons !== null && lessons.length > 0 && (
          <ul className={rows}>
            {lessons.map((lesson) => (
              <li key={lesson.id} className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <p className="min-w-48 flex-1 wrap-break-word">{lesson.text}</p>
                <Chip hue={lesson.isWay ? "sky" : "violet"}>
                  {lesson.isWay ? "How it is done" : "About you"}
                </Chip>
                <span className={`font-mono text-[11px] ${muted}`}>
                  {WHEN.format(new Date(lesson.at * 1000))}
                </span>
                <button
                  type="button"
                  className={ghostButton}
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
      </Section>
    </Page>
  );
}
