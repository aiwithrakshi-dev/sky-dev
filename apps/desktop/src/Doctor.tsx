import { useEffect, useId, useState } from "react";

import {
  checkCapture,
  checkControls,
  checkMicrophone,
  checkOverlay,
  checkShortcut,
  checkSpeech,
  checkStop,
  getVoiceStatus,
  type Report,
} from "./ipc";
import { Permissions } from "./Permissions";
import { button, card } from "./ui";

export function Doctor() {
  const [running, setRunning] = useState<string | null>(null);
  /** The talk shortcut as it is printed on the keyboard, once it is known. */
  const [talk, setTalk] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    getVoiceStatus().then(
      (status) => {
        if (current) setTalk(status.shortcutName);
      },
      // The check itself says what is wrong.
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, []);

  // Checks share the mouse and screen, so only one runs at a time.
  const check = { running, setRunning };
  return (
    <>
      <h1 className="text-xl font-semibold">Doctor</h1>
      <p className="mt-2 text-sm text-neutral-600 dark:text-neutral-400">
        Checks what Sky-Dev can do on this computer. Nothing runs until you press a button, and
        nothing is sent anywhere.
      </p>

      <Permissions />

      <h2 className="mt-8 font-medium">Checks</h2>
      <div className="mt-3 space-y-3">
        <Check
          {...check}
          title="See the screen"
          description="Takes one picture of each display and shows it here."
          run={checkCapture}
        />
        <Check
          {...check}
          title="Use the mouse and keyboard"
          description="Opens a small test window, then clicks and types in it. Your pointer will move for a few seconds."
          run={checkControls}
        />
        <Check
          {...check}
          title="Draw on the screen"
          description="Shows a pink square on every display for a few seconds. Clicks go through it."
          run={checkOverlay}
        />
        <Check
          {...check}
          title="Hear the microphone"
          description="Listens for three seconds and shows how loud it was. Say something after you press Test. Nothing is recorded or sent."
          run={checkMicrophone}
        />
        <Check
          {...check}
          title="Speak aloud"
          description="Says one sentence with your system’s voice, so turn the sound on. Nothing is sent anywhere."
          run={checkSpeech}
        />
        <Check
          {...check}
          title="Talk shortcut"
          description={`Press Test, then hold ${talk ?? "your talk shortcut"} for a moment and let go. You can change it under General.`}
          // Whatever is saved at that moment.
          run={async () => checkShortcut((await getVoiceStatus()).shortcut)}
        />
        <Check
          {...check}
          title="Stop with Esc"
          description="Press Test, then press Esc twice within one second. It works in any app."
          run={checkStop}
        />
      </div>
    </>
  );
}

interface CheckProps {
  title: string;
  description: string;
  run: () => Promise<Report>;
  running: string | null;
  setRunning: (title: string | null) => void;
}

function Check({ title, description, run, running, setRunning }: CheckProps) {
  const [report, setReport] = useState<Report | null>(null);
  const heading = useId();
  const action = useId();

  const start = async () => {
    setRunning(title);
    setReport(null);
    try {
      setReport(await run());
    } catch {
      setReport({
        passed: false,
        summary:
          "This check stopped unexpectedly. Quit Sky-Dev from its icon next to the clock, then try again.",
        items: [],
        pictures: [],
      });
    } finally {
      setRunning(null);
    }
  };

  return (
    <section aria-labelledby={heading} className={card}>
      <div className="flex items-start justify-between gap-4">
        <div>
          <h3 id={heading} className="text-sm font-medium">
            {title}
          </h3>
          <p className="mt-1 text-sm text-neutral-600 dark:text-neutral-400">{description}</p>
        </div>
        <button
          id={action}
          type="button"
          className={button}
          aria-labelledby={`${action} ${heading}`}
          disabled={running !== null}
          onClick={() => void start()}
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
    <div className="mt-3 border-t border-neutral-200 pt-3 text-sm dark:border-neutral-700">
      <p
        className={
          report.passed ? "text-green-800 dark:text-green-400" : "text-red-700 dark:text-red-400"
        }
      >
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
                <span className="text-neutral-600 dark:text-neutral-400"> – {item.detail}</span>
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
              className="max-h-40 rounded-md border border-neutral-200 dark:border-neutral-700"
            />
          ))}
        </div>
      )}
    </div>
  );
}
