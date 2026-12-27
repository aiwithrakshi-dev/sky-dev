import { Activity, RefreshCw } from "lucide-react";
import { useEffect, useId, useState } from "react";

import {
  checkCapture,
  checkControls,
  checkMicrophone,
  checkOverlay,
  checkShortcut,
  checkSpeech,
  checkStop,
  getModelsStatus,
  getVoiceStatus,
  testConnection,
  type ModelsStatus,
  type Report,
} from "./ipc";
import { ago } from "./Key";
import { Chip, Page, Section, Tile } from "./kit";
import { Permissions } from "./Permissions";
import { button, card, ghostButton, muted, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";

const LAST_RUN = "doctor-last-run";

interface Test {
  title: string;
  description: string;
  run: () => Promise<Report>;
  /** The user has to press something in it, so it does not run with all others. */
  needsThem?: boolean;
}

/** The checks have run now. */
function remember() {
  const now = Math.floor(Date.now() / 1000);
  localStorage.setItem(LAST_RUN, now.toString());
  return now;
}

/** `talk` is the talk shortcut as it is printed on the keyboard, once it is known. */
const testsWith = (talk: string | null): Test[] => [
  {
    title: "See the screen",
    description: "Takes one picture of each display and shows it here.",
    run: checkCapture,
  },
  {
    title: "Use the mouse and keyboard",
    description:
      "Opens a small test window, then clicks and types in it. Your pointer will move for a few seconds.",
    run: checkControls,
  },
  {
    title: "Draw on the screen",
    description: "Shows a pink square on every display for a few seconds. Clicks go through it.",
    run: checkOverlay,
  },
  {
    title: "Hear the microphone",
    description:
      "Listens for three seconds and shows how loud it was. Say something after you press Test. Nothing is recorded or sent.",
    run: checkMicrophone,
  },
  {
    title: "Speak aloud",
    description:
      "Says one sentence with your system’s voice, so turn the sound on. Nothing is sent anywhere.",
    run: checkSpeech,
  },
  {
    title: "Talk shortcut",
    description: `Press Test, then hold ${talk ?? "your talk shortcut"} for a moment and let go. You can change it under General.`,
    // Whatever is saved at that moment.
    run: async () => checkShortcut((await getVoiceStatus()).shortcut),
    needsThem: true,
  },
  {
    title: "Stop with Esc",
    description: "Press Test, then press Esc twice within one second. It works in any app.",
    run: checkStop,
    needsThem: true,
  },
];

const FAILED: Report = {
  passed: false,
  summary:
    "This check stopped unexpectedly. Quit Sky-Dev from its icon next to the clock, then try again.",
  items: [],
  pictures: [],
};

export function Doctor() {
  const [running, setRunning] = useState<string | null>(null);
  const [reports, setReports] = useState<Partial<Record<string, Report>>>({});
  const [talk, setTalk] = useState<string | null>(null);
  const [models, setModels] = useState<ModelsStatus | null>(null);
  /** What came of asking a provider, if it did not work. */
  const [refusals, setRefusals] = useState<Partial<Record<string, string>>>({});
  const [lastRun, setLastRun] = useState(() => Number(localStorage.getItem(LAST_RUN)) || null);
  const copying = useAction();

  useEffect(() => {
    let current = true;
    getVoiceStatus().then(
      (status) => {
        if (current) setTalk(status.shortcutName);
      },
      // The check itself says what is wrong.
      () => undefined,
    );
    getModelsStatus().then(
      (status) => {
        if (current) setModels(status);
      },
      // Its own page says what is wrong.
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, []);

  const tests = testsWith(talk);
  const start = async ({ title, run }: Test) => {
    setRunning(title);
    setReports((reports) => ({ ...reports, [title]: undefined }));
    const report = await run().catch(() => FAILED);
    setReports((reports) => ({ ...reports, [title]: report }));
    setRunning(null);
  };
  const providers =
    models?.providers.filter(({ id, hasKey }) =>
      id === "compatible" ? models.serverAddress !== null : hasKey,
    ) ?? [];
  const ask = async ({ id, name }: Provider) => {
    setRunning(name);
    const refusal = await testConnection(id).then(
      () => undefined,
      (error: unknown) => (typeof error === "string" ? error : "It did not answer. Try again."),
    );
    setRefusals((refusals) => ({ ...refusals, [id]: refusal }));
    setModels(await getModelsStatus().catch(() => models));
    setRunning(null);
  };
  // They share the mouse and the screen, so one runs after the other.
  const startAll = async () => {
    for (const test of tests) if (!test.needsThem) await start(test);
    for (const provider of providers) await ask(provider);
    setLastRun(remember());
  };

  const done = tests.flatMap(({ title }) => reports[title] ?? []);
  const passed = done.filter(({ passed }) => passed).length;
  const hue = done.length === 0 ? "sky" : passed === done.length ? "emerald" : "amber";
  const copy = () =>
    void copying.run(async () => {
      const lines = tests.flatMap(({ title }) => {
        const report = reports[title];
        if (!report) return [];
        const items = report.items.map(
          ({ label, detail, passed }) => `  ${passed ? "ok" : "FAILED"} ${label}: ${detail}`,
        );
        return [`${report.passed ? "Passed" : "FAILED"}: ${title}. ${report.summary}`, ...items];
      });
      await navigator.clipboard.writeText(lines.join("\n"));
      return "The report is copied. There are no pictures in it.";
    });

  return (
    <Page
      title="Doctor"
      about="Checks what Sky-Dev can do on this computer. Nothing runs until you press a button. Only the providers are asked something over the internet: which models they have."
    >
      <div className={`${card} flex flex-wrap items-center gap-3`}>
        <Tile hue={hue} icon={Activity} />
        <div className="min-w-40 flex-1">
          <p role="status" className="text-base font-medium">
            {running !== null
              ? `Checking: ${running}`
              : done.length === 0
                ? "Not checked yet"
                : `${passed.toString()} of ${done.length.toString()} checks passed`}
          </p>
          <p className={`text-xs ${muted}`}>
            {lastRun !== null && `Checked last ${ago(lastRun)}. `}
            Two checks need you to press keys. Start those below.
          </p>
        </div>
        {done.length > 0 && (
          <button type="button" className={ghostButton} disabled={running !== null} onClick={copy}>
            Copy the report
          </button>
        )}
        <button
          type="button"
          className={button}
          disabled={running !== null}
          onClick={() => void startAll()}
        >
          <RefreshCw aria-hidden="true" className="size-4" />
          Run the checks
        </button>
      </div>
      <OutcomeText outcome={copying.outcome} />

      <Permissions />

      {providers.length > 0 && (
        <Section title="Providers">
          {providers.map((provider) => (
            <Answers
              key={provider.id}
              provider={provider}
              refusal={refusals[provider.id]}
              running={running}
              onStart={() => void ask(provider)}
            />
          ))}
        </Section>
      )}

      <h2 className="pt-2 font-medium">On this computer</h2>
      <div className="space-y-3">
        {tests.map((test) => (
          <Check
            key={test.title}
            test={test}
            running={running}
            report={reports[test.title]}
            onStart={() => void start(test)}
          />
        ))}
      </div>
    </Page>
  );
}

type Provider = ModelsStatus["providers"][number];

interface AnswersProps {
  provider: Provider;
  refusal: string | undefined;
  running: string | null;
  onStart: () => void;
}

/** Whether a provider answers, and how fast. */
const Answers = ({ provider: { name, tested }, refusal, running, onStart }: AnswersProps) => (
  <div>
    <div className="flex items-center gap-3">
      <p className="min-w-0 flex-1 font-medium">{name}</p>
      {tested && (
        <span className="font-mono text-xs text-faint tabular-nums">
          {tested.ms.toString()} ms · {ago(tested.at)}
        </span>
      )}
      <Chip hue={refusal !== undefined ? "red" : tested ? "emerald" : "amber"}>
        {refusal !== undefined ? "No answer" : tested ? "Answers" : "Not tested"}
      </Chip>
      <button
        type="button"
        className={quietButton}
        aria-label={`Test ${name}`}
        disabled={running !== null}
        onClick={onStart}
      >
        {running === name ? "Testing…" : "Test"}
      </button>
    </div>
    {refusal !== undefined && (
      <p role="alert" className="mt-1 text-bad">
        {refusal}
      </p>
    )}
  </div>
);

interface CheckProps {
  test: Test;
  running: string | null;
  report: Report | undefined;
  onStart: () => void;
}

function Check({ test: { title, description }, running, report, onStart }: CheckProps) {
  const heading = useId();
  const action = useId();
  return (
    <section aria-labelledby={heading} className={card}>
      <div className="flex items-start justify-between gap-4">
        <div>
          <h3 id={heading} className="flex items-center gap-2 font-medium">
            {title}
            {report && (
              <span aria-hidden="true">
                <Chip hue={report.passed ? "emerald" : "red"}>
                  {report.passed ? "Passed" : "Failed"}
                </Chip>
              </span>
            )}
          </h3>
          <p className={`mt-0.5 text-xs ${muted}`}>{description}</p>
        </div>
        <button
          id={action}
          type="button"
          className={quietButton}
          aria-labelledby={`${action} ${heading}`}
          disabled={running !== null}
          onClick={onStart}
        >
          {running === title ? "Testing…" : "Test"}
        </button>
      </div>
      <div aria-live="polite">{report && <Result report={report} />}</div>
    </section>
  );
}

function Result({ report }: { report: Report }) {
  return (
    <div className="mt-3 border-t border-line pt-3 text-sm">
      <p className={report.passed ? "text-good" : "text-bad"}>
        <strong>{report.passed ? "Passed." : "Failed."}</strong> {report.summary}
      </p>
      {report.items.length > 0 && (
        <ul className="mt-2 space-y-1">
          {report.items.map((item) => (
            <li key={item.label} className="flex gap-2">
              <span aria-hidden="true">{item.passed ? "✓" : "✗"}</span>
              <span>
                {!item.passed && <span className="sr-only">Failed: </span>}
                {item.label}
                <span className="text-faint"> – {item.detail}</span>
              </span>
            </li>
          ))}
        </ul>
      )}
      {report.pictures.length > 0 && (
        <div className="mt-3 flex flex-wrap gap-3">
          {report.pictures.map((picture) => (
            <img
              key={picture.label}
              src={picture.source}
              alt={`What Sky-Dev sees on ${picture.label}`}
              className="max-h-40 rounded-md border border-line"
            />
          ))}
        </div>
      )}
    </div>
  );
}
