import { useEffect, useState } from "react";

import { getUsage, type Totals, type UsageSummary } from "./ipc";
import { card, muted } from "./ui";
import { OutcomeText, useAction } from "./useAction";

export function Usage() {
  const [usage, setUsage] = useState<UsageSummary | null>(null);
  const { outcome, run } = useAction();

  useEffect(() => {
    void run(async () => {
      setUsage(await getUsage());
      return null;
    });
  }, [run]);

  return (
    <>
      <h1 className="text-xl font-semibold">Usage</h1>
      <OutcomeText outcome={outcome} />
      {usage && (
        <>
          <p className={`mt-2 text-sm ${muted}`}>
            Tokens are counted by the provider. OpenRouter also reports the cost. For Anthropic and
            OpenAI it is an estimate, using their prices from {usage.pricesFrom}. Your provider’s
            bill is what counts.
          </p>
          <section aria-labelledby="today" className={`${card} mt-6`}>
            <h2 id="today" className="text-sm font-medium">
              Today
            </h2>
            <p className="mt-1 text-2xl font-semibold">{cost(usage.today)}</p>
            <p className={`mt-1 text-sm ${muted}`}>
              {number(usage.today.inputTokens)} tokens read, {number(usage.today.outputTokens)}{" "}
              written, in {number(usage.today.requests)} requests
            </p>
            {usage.today.unpricedRequests > 0 && (
              <p className={`mt-1 text-sm ${muted}`}>
                The cost leaves out {number(usage.today.unpricedRequests)} requests to models whose
                price is not known.
              </p>
            )}
          </section>

          <h2 className="mt-8 font-medium">By task</h2>
          {usage.tasks.length === 0 ? (
            <p className={`mt-2 text-sm ${muted}`}>Nothing yet.</p>
          ) : (
            <table className="mt-3 w-full text-left text-sm">
              <thead className={muted}>
                <tr>
                  <th className="py-1.5 font-normal">Task</th>
                  <th className="py-1.5 text-right font-normal">Read</th>
                  <th className="py-1.5 text-right font-normal">Written</th>
                  <th className="py-1.5 text-right font-normal">Cost</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-neutral-200 dark:divide-neutral-700">
                {usage.tasks.map((task) => (
                  <tr key={task.task}>
                    <td className="py-1.5">{task.task}</td>
                    <td className="py-1.5 text-right tabular-nums">{number(task.inputTokens)}</td>
                    <td className="py-1.5 text-right tabular-nums">{number(task.outputTokens)}</td>
                    <td className="py-1.5 text-right tabular-nums">{cost(task)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </>
      )}
    </>
  );
}

const number = (value: number) => value.toLocaleString("en-US");

function cost(totals: Totals) {
  if (totals.requests > 0 && totals.requests === totals.unpricedRequests) return "Not known";
  const dollars = totals.nanodollars / 1e9;
  if (dollars > 0 && dollars < 0.0001) return "Under $0.0001";
  return `$${dollars.toFixed(dollars === 0 || dollars >= 0.1 ? 2 : 4)}`;
}
