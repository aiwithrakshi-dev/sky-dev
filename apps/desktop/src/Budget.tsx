import { useId, useState } from "react";

import { Bar, Section } from "./kit";
import { NumberField } from "./NumberField";
import { muted, tick } from "./ui";
import { OutcomeText, useAction } from "./useAction";
import { useChoices } from "./useChoices";

/** What the field offers until the user has chosen an amount. */
const OFFERED_CENTS = 500;

/** How much Sky-Dev may spend on a day before it asks. `today` is what it has spent, in dollars. */
export function Budget({ today }: { today: number }) {
  const about = useId();
  const { choices, outcome: loaded, save } = useChoices();
  const { outcome, run } = useAction();
  /** Comes back when they turn it on again. */
  const [before, setBefore] = useState(OFFERED_CENTS);
  const saved = choices?.budgetCents ?? null;
  const cents = saved ?? before;

  const keep = (budgetCents: number | null, message: string | null = null) =>
    run(async () => {
      await save({ budgetCents });
      return message;
    });

  const isOver = saved !== null && today >= saved / 100;
  return (
    <Section label="Daily budget">
      <div>
        <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
          <div className="min-w-48 flex-1">
            <h2 className="font-medium">Daily budget</h2>
            <p id={about} className={`mt-0.5 text-xs ${muted}`}>
              Then a task waits and asks you whether it goes on. Requests whose price is not known
              do not count.
            </p>
          </div>
          <NumberField
            before="$"
            after="a day"
            name="Dollars a day"
            value={cents / 100}
            least={0.1}
            most={1000}
            decimals={2}
            disabled={saved === null}
            onSave={(dollars) => keep(Math.round(dollars * 100), "Saved.")}
          />
          <input
            type="checkbox"
            className={tick}
            aria-label="Ask me before I spend more than"
            aria-describedby={about}
            checked={saved !== null}
            disabled={choices === null}
            onChange={(event) => {
              setBefore(cents);
              void keep(event.target.checked ? cents : null);
            }}
          />
        </div>
        {saved !== null && (
          <div className="mt-3 space-y-2">
            <Bar part={today / (saved / 100)} {...(isOver ? { className: "bg-red-solid" } : {})} />
            <p className={`text-xs ${muted}`}>
              ${today.toFixed(2)} of ${(saved / 100).toFixed(2)} used today. It begins again at
              midnight.
            </p>
          </div>
        )}
        <OutcomeText outcome={loaded} />
        <OutcomeText outcome={outcome} />
      </div>
    </Section>
  );
}
