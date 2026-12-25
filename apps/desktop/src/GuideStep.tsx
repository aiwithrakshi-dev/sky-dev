import { DeedIcon } from "./icons";
import { clearMarks, doItForMe, needHelp, showAgain, type Task } from "./ipc";
import { wordsOf } from "./task";
import { muted, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";

/**
 * The step that the user is to do, in full: what the model says about it, and
 * below it exactly what Sky-Dev has marked on the screen.
 */
export function GuideStep({ task }: { task: Task }) {
  const { busy, outcome, run } = useAction();
  const step = task.steps.findLast(({ deed }) => deed !== null);
  const isTheirTurn = task.phase === "yourTurn";
  const action = (name: string, act: () => Promise<unknown>, disabled = false) => (
    <button
      type="button"
      className={quietButton}
      disabled={busy || disabled}
      onClick={() =>
        void run(async () => {
          await act();
          return null;
        })
      }
    >
      {name}
    </button>
  );
  return (
    <>
      {step && (isTheirTurn || task.phase === "paused") && (
        <div className="mt-2 space-y-1 wrap-break-word">
          <p className="font-medium whitespace-pre-wrap">{wordsOf(step)}</p>
          {step.purpose.trim() !== "" && (
            <p className={`flex gap-1.5 ${muted}`}>
              {step.deed && <DeedIcon deed={step.deed} />}
              <span className="line-clamp-4 min-w-0">{step.description}</span>
            </p>
          )}
          {step.caution && <p className="text-amber-800 dark:text-amber-300">{step.caution}</p>}
        </div>
      )}
      <div className="mt-3 flex flex-wrap gap-2">
        {action("Show again", showAgain, !isTheirTurn)}
        {action("I need help", needHelp, !isTheirTurn)}
        {task.marks && action("Clear marks", clearMarks)}
        {action("Do it for me", doItForMe)}
      </div>
      <OutcomeText outcome={outcome} />
    </>
  );
}

/** The same for someone who hears the screen instead of seeing it. */
export function StepAloud({ task }: { task: Task }) {
  const step = task.phase === "yourTurn" ? task.steps.at(-1) : undefined;
  return (
    <p role="status" className="sr-only">
      {step &&
        [step.caution, wordsOf(step), step.description]
          .filter((part, index, all) => part !== null && all.indexOf(part) === index)
          .join(" ")}
    </p>
  );
}
