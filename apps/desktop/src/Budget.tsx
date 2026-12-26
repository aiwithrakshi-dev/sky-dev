import { useId, useState } from "react";

import { NumberField } from "./NumberField";
import { card, muted } from "./ui";
import { OutcomeText, useAction } from "./useAction";
import { useChoices } from "./useChoices";

/** What the field offers until the user has chosen an amount. */
const OFFERED_CENTS = 500;

/** How much Sky-Dev may spend on a day before it asks. */
export function Budget() {
  const heading = useId();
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

  return (
    <section aria-labelledby={heading} className={`${card} mt-6 text-sm`}>
      <h2 id={heading} className="font-medium">
        Daily budget
      </h2>
      <div className="mt-2 flex flex-wrap items-center gap-2">
        <label className="flex items-center gap-3">
          <input
            type="checkbox"
            className="accent-teal-700"
            aria-describedby={about}
            checked={saved !== null}
            disabled={choices === null}
            onChange={(event) => {
              setBefore(cents);
              void keep(event.target.checked ? cents : null);
            }}
          />
          Ask me before I spend more than
        </label>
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
      </div>
      <p id={about} className={`mt-2 ${muted}`}>
        Then a task waits and asks you whether it goes on. Requests whose price is not known do not
        count.
      </p>
      <OutcomeText outcome={loaded} />
      <OutcomeText outcome={outcome} />
    </section>
  );
}
