import { ChartColumn } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";

import { Budget } from "./Budget";
import { cost } from "./cost";
import { exportUsage, getUsage, type UsageSummary } from "./ipc";
import { Bar, Empty, Page, Section, SOLID, type Hue } from "./kit";
import { card, muted, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";

const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const PROVIDER_HUES: Hue[] = ["violet", "emerald", "sky", "pink", "amber"];

export function Usage() {
  const [usage, setUsage] = useState<UsageSummary | null>(null);
  const { outcome, run } = useAction();
  const saving = useAction();

  useEffect(() => {
    void run(async () => {
      setUsage(await getUsage());
      return null;
    });
  }, [run]);

  const isNew = usage?.tasks.length === 0 && usage.today.requests === 0;
  return (
    <Page
      title="Usage"
      about="Your own keys, your own bill. Sky-Dev shows what each task has cost."
      action={
        usage &&
        !isNew && (
          <button
            type="button"
            className={quietButton}
            disabled={saving.busy}
            onClick={() => void saving.run(async () => `Saved as ${await exportUsage()}`)}
          >
            Export as a table
          </button>
        )
      }
    >
      <OutcomeText outcome={outcome} />
      <OutcomeText outcome={saving.outcome} />
      {usage && isNew && (
        <Empty
          hue="orange"
          icon={ChartColumn}
          title="Nothing used yet"
          about="After your first task you see here what it has cost."
        />
      )}
      {usage && (
        <>
          {!isNew && (
            <div className="grid gap-4 min-[640px]:grid-cols-3">
              <Figure name="Today" hue="orange" value={cost(usage.today)}>
                spent today
              </Figure>
              <Figure name="This week" hue="pink" value={cost(usage.week)}>
                in the last 7 days
              </Figure>
              <Figure name="Tasks" hue="violet" value={number(usage.tasksThisWeek)}>
                tasks in the last 7 days
              </Figure>
            </div>
          )}
          <Budget today={usage.today.nanodollars / 1e9} />
          {!isNew && (
            <>
              <div className="grid gap-4 min-[860px]:grid-cols-[3fr_2fr]">
                <Providers usage={usage} />
                <Week days={usage.days} />
              </div>
              <Tasks usage={usage} />
            </>
          )}
          <p className={`text-xs ${muted}`}>
            Today: {number(usage.today.inputTokens)} tokens read, {number(usage.today.outputTokens)}{" "}
            written, in {number(usage.today.requests)} requests.
            {usage.today.unpricedRequests > 0 &&
              ` The cost leaves out ${number(usage.today.unpricedRequests)} requests to models whose price is not known.`}{" "}
            Tokens are counted by the provider. OpenRouter also reports the cost. For Anthropic and
            OpenAI it is an estimate, using their prices from {usage.pricesFrom}. Your provider’s
            bill is what counts.
          </p>
        </>
      )}
    </Page>
  );
}

const GLOWS: Partial<Record<Hue, string>> = {
  orange: "bg-orange-solid",
  pink: "bg-pink-solid",
  violet: "bg-violet-solid",
};

interface FigureProps {
  name: string;
  hue: Hue;
  value: string;
  children: ReactNode;
}

const Figure = ({ name, hue, value, children }: FigureProps) => (
  <section aria-label={name} className={`${card} relative overflow-hidden p-5`}>
    <span
      aria-hidden="true"
      className={`absolute -top-10 -right-10 size-32 rounded-full opacity-(--glow) blur-2xl ${GLOWS[hue] ?? ""}`}
    />
    <span aria-hidden="true" className={`block size-3 rounded-sm ${SOLID[hue]}`} />
    <p className="mt-3 text-[30px]/9 font-semibold tracking-[-0.015em] tabular-nums">{value}</p>
    <p className={`mt-1 text-xs ${muted}`}>{children}</p>
  </section>
);

function Providers({ usage: { byProvider } }: { usage: UsageSummary }) {
  const most = Math.max(1, ...byProvider.map(({ nanodollars }) => nanodollars));
  return (
    <Section title="This week by provider">
      {byProvider.length === 0 && <p className={muted}>Nothing in the last 7 days.</p>}
      {byProvider.map((one, index) => (
        <div key={one.provider} className="space-y-1.5">
          <div className="flex items-baseline gap-2 text-xs">
            <span className="font-medium">{one.provider}</span>
            <span className={`min-w-0 flex-1 ${muted}`}>
              {number(one.tasks)} {one.tasks === 1 ? "task" : "tasks"} ·{" "}
              {number(one.inputTokens + one.outputTokens)} tokens
            </span>
            <span className="font-mono text-[11px]">{cost(one)}</span>
          </div>
          <Bar
            part={one.nanodollars / most}
            className={SOLID[PROVIDER_HUES[index % PROVIDER_HUES.length] ?? "violet"]}
          />
        </div>
      ))}
    </Section>
  );
}

/** Seven bars. The table for screen readers says the same. */
function Week({ days }: Pick<UsageSummary, "days">) {
  const most = Math.max(1, ...days.map(({ nanodollars }) => nanodollars));
  return (
    <Section title="Last 7 days">
      <ol className="flex h-28 items-end justify-between gap-2">
        {days.map(({ weekday, nanodollars }, index) => {
          const name = DAYS[weekday] ?? "";
          const isToday = index === days.length - 1;
          return (
            <li
              // They never move while they are shown.
              key={index}
              title={`${name}: $${(nanodollars / 1e9).toFixed(2)}`}
              className="flex h-full flex-1 flex-col items-center justify-end gap-2"
            >
              <span
                aria-hidden="true"
                className={`min-h-1 w-full max-w-6 rounded-md ${isToday ? "bg-orange-solid" : "bg-active"}`}
                style={{ height: `${((80 * nanodollars) / most).toFixed(1)}%` }}
              />
              <span
                aria-hidden="true"
                className={`font-mono text-[11px] ${isToday ? "text-ink" : muted}`}
              >
                {name.slice(0, 1)}
              </span>
              <span className="sr-only">
                {name}: ${(nanodollars / 1e9).toFixed(2)}
              </span>
            </li>
          );
        })}
      </ol>
    </Section>
  );
}

const Tasks = ({ usage }: { usage: UsageSummary }) => (
  <Section title="By task">
    <table className="w-full text-left">
      <thead className={`text-xs ${muted}`}>
        <tr>
          <th className="pb-2 font-normal">Task</th>
          <th className="pb-2 text-right font-normal">Read</th>
          <th className="pb-2 text-right font-normal">Written</th>
          <th className="pb-2 text-right font-normal">Cost</th>
        </tr>
      </thead>
      <tbody className="divide-y divide-line">
        {usage.tasks.map((task) => (
          <tr key={task.task}>
            <td className="py-2 wrap-break-word">{task.task}</td>
            <td className="py-2 text-right tabular-nums">{number(task.inputTokens)}</td>
            <td className="py-2 text-right tabular-nums">{number(task.outputTokens)}</td>
            <td className="py-2 text-right font-mono text-xs">{cost(task)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  </Section>
);

const number = (value: number) => value.toLocaleString("en-US");
