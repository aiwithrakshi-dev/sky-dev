import { Check, ChevronDown, Clock, Search, TriangleAlert, X } from "lucide-react";
import { useCallback, useEffect, useId, useRef, useState } from "react";

import { cost, counted, duration } from "./cost";
import { ChoiceSwitch } from "./General";
import {
  exportHistory,
  getHistory,
  openPictures,
  wipeHistory,
  type Choices,
  type PastTask,
} from "./ipc";
import { Chip, Empty, Page, Row, Section, Segmented, type Option } from "./kit";
import { modeOf } from "./modes";
import { bad, dangerButton, field, good, inFull, muted, quietButton, rows } from "./ui";
import { OutcomeText, useAction } from "./useAction";
import { useChoices, type Save } from "./useChoices";

/** The way the user's own system writes a date. */
const WHEN = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
const TIME = new Intl.DateTimeFormat(undefined, { timeStyle: "short" });

const KEEP: { days: number | null; name: string }[] = [
  { days: 7, name: "7 days" },
  { days: 30, name: "30 days" },
  { days: 90, name: "90 days" },
  { days: null, name: "As long as there is room" },
];

type Kind = "all" | "done" | "stopped";
const KINDS: Option<Kind>[] = [
  { id: "all", name: "All" },
  { id: "done", name: "Done" },
  { id: "stopped", name: "Not finished" },
];

export function History() {
  const { choices, outcome, save } = useChoices();
  return (
    <Page
      title="History"
      about="Every task that Sky-Dev has done on this computer. Nothing of it is sent anywhere."
    >
      <OutcomeText outcome={outcome} />
      {choices && <Tasks keeps={choices.keepsHistory} choices={choices} save={save} />}
    </Page>
  );
}

interface KeptProps {
  choices: Choices;
  save: Save;
  onErased: () => void;
}

/** What stays on this computer when a task has ended. */
function Kept({ choices, save, onErased }: KeptProps) {
  const id = useId();
  const { outcome, run } = useAction();

  return (
    <Section label="What is kept">
      <ChoiceSwitch
        option="keepsHistory"
        label="Keep a history of my tasks"
        about="It is only on this computer: what you asked, the steps, how it ended and what it cost."
        choices={choices}
        save={save}
      />
      <Row
        title={<label htmlFor={id}>Keep it for</label>}
        about="Older tasks go by themselves"
        below={<OutcomeText outcome={outcome} />}
      >
        <select
          id={id}
          className={`${field} w-52`}
          disabled={!choices.keepsHistory}
          value={choices.historyDays ?? ""}
          onChange={(event) => {
            const historyDays = event.target.value === "" ? null : Number(event.target.value);
            void run(async () => {
              await save({ historyDays });
              return null;
            });
          }}
        >
          {KEEP.map(({ days, name }) => (
            <option key={name} value={days ?? ""}>
              {name}
            </option>
          ))}
        </select>
      </Row>
      <div>
        <ChoiceSwitch
          option="keepsPictures"
          label="Keep the pictures of each task, to find mistakes"
          about="They show what was on your screen. They stay on this computer and take up space, until you delete them together with the history."
          choices={choices}
          save={save}
        />
        {choices.keepsPictures && (
          <button
            type="button"
            className={`${quietButton} mt-2`}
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
      </div>
      <EraseHistory onErased={onErased} />
    </Section>
  );
}

/** Takes every task off this computer, once the user has said so twice. */
export function EraseHistory({ onErased }: { onErased?: () => void }) {
  const question = useId();
  const { outcome, run } = useAction();
  const [asking, setAsking] = useState(false);
  const wasAsking = useRef(false);
  const keepButton = useRef<HTMLButtonElement>(null);
  const eraseButton = useRef<HTMLButtonElement>(null);

  // The button that was pressed makes room for the others, and comes back.
  useEffect(() => {
    if (asking) keepButton.current?.focus();
    else if (wasAsking.current) eraseButton.current?.focus();
    wasAsking.current = asking;
  }, [asking]);

  const erase = () => {
    setAsking(false);
    void run(async () => {
      await wipeHistory();
      onErased?.();
      return "The history is gone.";
    });
  };

  return (
    <Row
      title="Erase all history"
      about="Removes every saved task and its pictures from this computer"
      below={<OutcomeText outcome={outcome} />}
    >
      {asking ? (
        <div role="group" aria-labelledby={question} className="flex flex-wrap items-center gap-2">
          <p id={question} className="mr-1">
            Erase all of it? This cannot be undone.
          </p>
          <button type="button" className={dangerButton} onClick={erase}>
            Erase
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
          ref={eraseButton}
          type="button"
          className={dangerButton}
          aria-label="Erase all history"
          onClick={() => {
            setAsking(true);
          }}
        >
          Erase
        </button>
      )}
    </Row>
  );
}

function Tasks({ keeps, choices, save }: { keeps: boolean; choices: Choices; save: Save }) {
  const [tasks, setTasks] = useState<PastTask[] | null>(null);
  const { outcome, run } = useAction();
  const [search, setSearch] = useState("");
  const [kind, setKind] = useState<Kind>("all");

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

  const wanted = search.trim().toLowerCase();
  const shown = (tasks ?? []).filter(
    (task) =>
      (kind === "all" || (kind === "done") === (task.worked === true)) &&
      `${task.request} ${task.outcome}`.toLowerCase().includes(wanted),
  );
  const hasTasks = tasks !== null && tasks.length > 0;

  return (
    <>
      {tasks?.length === 0 && (
        <Empty
          hue="sky"
          icon={Clock}
          title="No tasks yet"
          about={
            keeps ? "Each task appears here when it ends." : "Sky-Dev does not keep a history now."
          }
        />
      )}
      {hasTasks && (
        <div className="flex flex-wrap items-center gap-2">
          <div className="relative min-w-48 flex-1">
            <Search
              aria-hidden="true"
              className="pointer-events-none absolute top-2.5 left-3 size-4 text-faint"
            />
            <input
              type="search"
              aria-label="Search your tasks"
              placeholder="Search tasks"
              className={`${field} w-full pl-9`}
              value={search}
              onChange={(event) => {
                setSearch(event.target.value);
              }}
            />
          </div>
          <Segmented
            label="Which tasks"
            name="kind"
            options={KINDS}
            value={kind}
            onChange={setKind}
          />
          <button
            type="button"
            className={quietButton}
            onClick={() => void run(async () => `Saved as ${await exportHistory()}`)}
          >
            Export as a table
          </button>
        </div>
      )}
      <OutcomeText outcome={outcome} />
      {hasTasks && (
        <Section label="Your tasks">
          {shown.length === 0 && (
            <p className={muted}>Nothing fits that. Search for something else.</p>
          )}
          {shown.length > 0 && (
            <ul className={rows}>
              {shown.map((task) => (
                <Past key={task.id} task={task} />
              ))}
            </ul>
          )}
        </Section>
      )}
      <Kept choices={choices} save={save} onErased={() => void run(look)} />
    </>
  );
}

/** How it ended, for the eye. The words say it as well. */
function Ending({ worked }: Pick<PastTask, "worked">) {
  const [Sign, tint] =
    worked === null
      ? ([TriangleAlert, "text-amber-solid"] as const)
      : worked
        ? ([Check, "text-emerald-solid"] as const)
        : ([X, "text-red-solid"] as const);
  return <Sign aria-hidden="true" className={`size-4 shrink-0 ${tint}`} />;
}

/** "Today 14:02", as people say it. */
function when(date: Date) {
  const day = (offset: number) => {
    const other = new Date();
    other.setDate(other.getDate() - offset);
    return other.toDateString();
  };
  const time = TIME.format(date);
  if (date.toDateString() === day(0)) return `Today ${time}`;
  return date.toDateString() === day(1) ? `Yesterday ${time}` : WHEN.format(date);
}

function Past({ task }: { task: PastTask }) {
  const [open, setOpen] = useState(false);
  const began = new Date(task.at * 1000);
  const mode = task.mode === "talk" ? null : modeOf(task.mode);
  const facts = [
    task.steps.length > 0 && counted(task.steps.length, "step"),
    task.seconds !== null && task.mode !== "talk" && duration(task.seconds),
    task.worked === null && "not finished",
    task.worked === false && "stopped",
  ].filter((fact) => typeof fact === "string");

  return (
    <li>
      <button
        type="button"
        aria-expanded={open}
        className="-mx-2 flex w-[calc(100%+1rem)] items-center gap-3 rounded-lg px-2 py-1 text-left hover:bg-hover"
        onClick={() => {
          setOpen(!open);
        }}
      >
        <Ending worked={task.worked} />
        <span className="min-w-0 flex-1">
          <span className="block truncate font-medium">{task.request}</span>
          <span className={`mt-0.5 block text-xs ${muted}`}>
            <time dateTime={began.toISOString()}>{when(began)}</time>
            {facts.map((fact) => ` · ${fact}`)}
          </span>
        </span>
        <Chip hue={mode?.hue ?? "pink"}>{mode?.name ?? "Talk"}</Chip>
        <span className="w-18 shrink-0 text-right font-mono whitespace-nowrap text-xs text-soft tabular-nums">
          <span className="sr-only">Cost: </span>
          {cost(task.cost)}
        </span>
        <ChevronDown
          aria-hidden="true"
          className={`size-4 shrink-0 text-faint ${open ? "rotate-180" : ""}`}
        />
      </button>
      {open && (
        <div className="space-y-2 pt-2 pb-1 pl-7">
          <p className={`max-h-40 ${inFull}`}>{task.request}</p>
          {task.worked === null ? (
            <p>Sky-Dev was closed before it ended.</p>
          ) : (
            <div className={`max-h-40 ${inFull}`}>
              <span className={task.worked ? good : bad}>
                {task.worked ? "✓ Finished" : "Not finished"}
              </span>
              {task.outcome && ` – ${task.outcome}`}
            </div>
          )}
          {task.steps.length > 0 && (
            <ol
              aria-label="Steps"
              className="max-h-56 list-decimal space-y-1 overflow-y-auto pl-7 text-soft"
            >
              {task.steps.map((step, index) => (
                // They never change.
                <li key={index} className="wrap-break-word">
                  {step}
                </li>
              ))}
            </ol>
          )}
        </div>
      )}
    </li>
  );
}
