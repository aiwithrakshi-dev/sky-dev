import { DeedIcon } from "./icons";
import { clearMarks, doItForMe, needHelp, showAgain, type Step, type Task } from "./ipc";
import { currentStep, wordsOf } from "./task";
import { muted, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";

/**
 * The step that the user is to do, in full: what the model says about it, and
 * below it exactly what Sky-Dev has marked on the screen. What was explained
 * just before it comes first.
 */
export function GuideStep({ task }: { task: Task }) {
  const { busy, outcome, run } = useAction();
  const { explained, step } = currentStep(task);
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
          {explained.map((step, index) => (
            // They never change or move once they are there.
            <div key={index}>
              <p className="whitespace-pre-wrap">{wordsOf(step)}</p>
              <Caution step={step} />
            </div>
          ))}
          <p className={`font-medium ${inFull}`}>{wordsOf(step)}</p>
          {step.purpose.trim() !== "" && (
            <div className={`flex gap-1.5 ${muted}`}>
              {step.deed && <DeedIcon deed={step.deed} />}
              <p className={`min-w-0 ${inFull}`}>{step.description}</p>
            </div>
          )}
          <Caution step={step} />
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

/** What the user is to type may be a whole letter. */
const inFull = "max-h-40 overflow-y-auto whitespace-pre-wrap";

const Caution = ({ step: { caution } }: { step: Step }) =>
  caution && <p className="text-amber-800 dark:text-amber-300">{caution}</p>;

/** The same for someone who hears the screen instead of seeing it. */
export function StepAloud({ task }: { task: Task }) {
  const { explained, step } = currentStep(task);
  const parts = [...explained, ...(step ? [step] : [])].flatMap((step) => [
    step.caution,
    wordsOf(step),
    // An explanation has no words but its own.
    step.deed && step.description,
  ]);
  return (
    <p role="status" className="sr-only">
      {task.phase === "yourTurn" &&
        parts.filter((part, index, all) => part !== null && all.indexOf(part) === index).join(" ")}
    </p>
  );
}
