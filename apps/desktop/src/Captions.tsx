import { Check, Loader, TriangleAlert } from "lucide-react";
import { useState } from "react";

import { cost, counted, duration, short } from "./cost";
import { openSettings, type Task } from "./ipc";
import { Kingfisher } from "./Kingfisher";
import { Key, Tile } from "./kit";
import { Sheet, type State } from "./Sheet";
import { wordsOf } from "./task";
import { button, ghostButton, inFull, link, muted, quietButton } from "./ui";
import type { Caption } from "./useCaptions";

interface Props {
  captions: Caption[];
  task: Task;
  state: State;
  /** It works by itself, and somebody should see that. */
  isWorking: boolean;
  showsBird: boolean;
  /** The language that both speak, such as "kn". */
  lang: string | undefined;
  /** The pointer or the keyboard has come, or has left. */
  onTouch: (isTouched: boolean) => void;
  onTryAgain: () => void;
  /** Opens the line to type in. */
  onNewTask: () => void;
}

const LOOKS: Record<Caption["kind"], string> = {
  warning: "text-amber-ink",
  heard: `text-[15px] ${muted}`,
  said: "text-base leading-normal",
  done: "text-base leading-normal",
  failed: "text-base leading-normal",
  step: "font-medium",
  note: muted,
};
/** What the two say to each other is in the language that both speak. */
const SPOKEN: Caption["kind"][] = ["heard", "said", "done", "failed"];

/** What the user says and what Sky-Dev answers, in full. */
export function Captions({
  captions,
  task,
  state,
  isWorking,
  showsBird,
  lang,
  onTouch,
  onTryAgain,
  onNewTask,
}: Props) {
  const step = isWorking ? captions.find(({ kind }) => kind === "step") : undefined;
  const others = captions.filter((caption) => caption !== step);
  return (
    // Always there, so that screen readers say the changes. A status counts as one piece
    // otherwise, and they would say all of it with each change.
    <div role="status" aria-atomic="false">
      {captions.length > 0 && (
        <Sheet
          state={state}
          aria-label="Captions"
          aside={step && lastNumber(task)}
          footer={
            step && (
              <>
                <span className="min-w-0 flex-1">Say “stop” or “pause”, or move your mouse</span>
                <Key>Esc</Key>
                <Key>Esc</Key>
                <span>Stop</span>
              </>
            )
          }
          onPointerEnter={() => {
            onTouch(true);
          }}
          onPointerLeave={() => {
            onTouch(false);
          }}
          onFocus={() => {
            onTouch(true);
          }}
          onBlur={() => {
            onTouch(false);
          }}
        >
          <div className="space-y-2">
            {others.map(({ kind, text }) =>
              kind === "done" || kind === "failed" ? (
                <Ending
                  key={`${kind} ${text}`}
                  worked={kind === "done"}
                  text={text}
                  lang={lang}
                  task={task}
                  onTryAgain={onTryAgain}
                  onNewTask={onNewTask}
                />
              ) : (
                <p
                  key={kind === "said" ? kind : `${kind} ${text}`}
                  lang={SPOKEN.includes(kind) ? lang : undefined}
                  className={`max-h-52 ${inFull} ${LOOKS[kind]}`}
                >
                  {kind === "heard" && <span className="sr-only">You: </span>}
                  {kind === "said" ? <Answer text={text} /> : text}
                </p>
              ),
            )}
            {step && (
              <div className="flex items-center gap-4">
                {showsBird && <Kingfisher className="w-22 shrink-0" />}
                <div className="min-w-0 flex-1">
                  <p aria-hidden="true" className="text-lg/7 font-semibold">
                    <span className="rainbow-word">Working</span> on it
                  </p>
                  <Before task={task} />
                  <p className={`flex gap-2 text-soft`}>
                    <Loader
                      aria-hidden="true"
                      className="mt-1 size-3.5 shrink-0 text-indigo-solid motion-safe:animate-spin"
                    />
                    <span className={`max-h-20 min-w-0 ${inFull}`}>{step.text}</span>
                  </p>
                </div>
              </div>
            )}
            {step && (
              <div aria-hidden="true" className="h-1 overflow-hidden rounded-full bg-hover">
                <div className="rainbow-line goes-on h-full w-1/3 rounded-full" />
              </div>
            )}
          </div>
        </Sheet>
      )}
    </div>
  );
}

const lastNumber = ({ steps }: Task) => {
  const last = steps.findLast(({ deed }) => deed !== null);
  return last && `Step ${last.number.toString()}`;
};

/** What is done already. Screen readers have heard each of these when it began. */
function Before({ task }: { task: Task }) {
  const done = task.steps.filter(({ deed }) => deed !== null).slice(0, -1);
  return (
    <ul aria-hidden="true" className="mt-1">
      {done.slice(-3).map((step) => (
        <li key={step.number} className={`flex items-center gap-2 ${muted}`}>
          <Check className="size-3.5 shrink-0 text-emerald-solid" />
          <span className="truncate">{step.description}</span>
        </li>
      ))}
    </ul>
  );
}

interface EndingProps extends Pick<Props, "task" | "lang" | "onTryAgain" | "onNewTask"> {
  worked: boolean;
  text: string;
}

/** How a task ended, and what can be done next. */
function Ending({ worked, text, task, lang, onTryAgain, onNewTask }: EndingProps) {
  const [open, setOpen] = useState(false);
  const steps = task.steps.length;
  const { used, result } = task;
  const tokens = used.inputTokens + used.outputTokens;
  const facts = [
    steps > 0 && counted(steps, "step"),
    result && duration(result.seconds),
    tokens > 0 && `${cost(used)} · ${short(tokens)} tokens`,
  ].filter((fact) => typeof fact === "string");
  // Another one may do better, or the key is no good.
  const isAboutModel = !worked && /\b(model|key|credit|provider)\b/i.test(text);
  return (
    <>
      <div className="flex gap-3.5">
        <Tile hue={worked ? "emerald" : "red"} icon={worked ? Check : TriangleAlert} />
        <p lang={lang} className={`max-h-52 min-w-0 flex-1 self-center ${inFull} ${LOOKS.done}`}>
          {text}
        </p>
      </div>
      <ul aria-label="About this task" className="flex flex-wrap gap-1.5 pt-1">
        {facts.map((fact) => (
          <li
            key={fact}
            className="rounded-full border border-line bg-subtle px-2 py-0.5 font-mono text-[11px] text-soft tabular-nums"
          >
            {fact}
          </li>
        ))}
      </ul>
      {open && (
        <ol
          aria-label="Steps"
          className="max-h-40 list-decimal space-y-1 overflow-y-auto pl-7 text-soft"
        >
          {task.steps.map((step, index) => (
            // They never change.
            <li key={index} className="wrap-break-word">
              {step.deed ? step.description : wordsOf(step)}
            </li>
          ))}
        </ol>
      )}
      <div className="flex flex-wrap items-center gap-2 pt-1">
        {steps > 0 && (
          <button
            type="button"
            aria-expanded={open}
            className={`${link} mr-auto`}
            onClick={() => {
              setOpen(!open);
            }}
          >
            {open ? "Hide steps" : "View steps"}
          </button>
        )}
        {isAboutModel && (
          <button
            type="button"
            className={`${quietButton} ${steps > 0 ? "" : "ml-auto"}`}
            onClick={() => void openSettings("Providers & models")}
          >
            Switch model
          </button>
        )}
        <button
          type="button"
          className={`${worked ? ghostButton : button} ${steps > 0 || isAboutModel ? "" : "ml-auto"}`}
          onClick={worked ? onNewTask : onTryAgain}
        >
          {worked ? "New task" : "Try again"}
        </button>
      </div>
    </>
  );
}

/**
 * It comes sentence by sentence. Each one gets an element of its own, so that screen
 * readers do not begin anew with every sentence.
 */
function Answer({ text }: { text: string }) {
  const [sentences, setSentences] = useState([text]);
  const before = sentences.join("");
  if (text !== before) {
    setSentences(text.startsWith(before) ? [...sentences, text.slice(before.length)] : [text]);
  }
  // None of them changes or moves once it is there.
  return sentences.map((sentence, index) => <span key={index}>{sentence}</span>);
}
