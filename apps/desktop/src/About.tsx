import { useEffect, useId, useRef, useState, type Ref } from "react";

import { getAppInfo, type AppInfo, type Choices } from "./ipc";
import { bad, button, card, link, muted, quietButton, tick } from "./ui";
import { Downloaded, sentenceOf, useUpdate } from "./UpdateNotice";
import { OutcomeText, useAction } from "./useAction";
import type { Save } from "./useChoices";

const OS_NAMES: Record<string, string> = { macos: "macOS", windows: "Windows" };

/** The way the user's own system writes a date. */
const WHEN = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

/** One of the parts below. */
const part = "mt-4 border-t border-neutral-200 pt-4 dark:border-neutral-700";

interface ChoiceProps {
  choices: Choices | null;
  save: Save;
}

interface Props extends ChoiceProps {
  /** Opens the page with the licences. The keyboard comes back to it from there. */
  licencesButton: Ref<HTMLButtonElement>;
  onLicences: () => void;
}

/** Which version this is, whether there is a newer one, and what is inside. */
export function About({ choices, save, licencesButton, onLicences }: Props) {
  const heading = useId();
  return (
    <section aria-labelledby={heading} className={`${card} mt-6 text-sm`}>
      <h2 id={heading} className="font-medium">
        About Sky-Dev
      </h2>
      <ThisVersion />
      <Updates choices={choices} save={save} />
      <div className={part}>
        <button ref={licencesButton} type="button" className={link} onClick={onLicences}>
          Open-source licences
        </button>
      </div>
    </section>
  );
}

type State = { status: "loading" } | { status: "ready"; info: AppInfo } | { status: "failed" };

function ThisVersion() {
  const [state, setState] = useState<State>({ status: "loading" });

  useEffect(() => {
    let current = true;
    getAppInfo().then(
      (info) => {
        if (current) setState({ status: "ready", info });
      },
      () => {
        if (current) setState({ status: "failed" });
      },
    );
    return () => {
      current = false;
    };
  }, []);

  if (state.status === "loading") return null;
  if (state.status === "failed") {
    return (
      <p role="alert" className={`mt-2 ${bad}`}>
        Sky-Dev could not read its version. Quit Sky-Dev from its icon next to the clock, then open
        it again.
      </p>
    );
  }
  const { version, os, arch } = state.info;
  return (
    <dl className="mt-1 divide-y divide-neutral-200 dark:divide-neutral-700">
      <Row label="Version" value={version} />
      <Row label="System" value={`${OS_NAMES[os] ?? os} (${arch})`} />
    </dl>
  );
}

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex justify-between gap-3 py-2">
      <dt className={muted}>{label}</dt>
      <dd>{value}</dd>
    </div>
  );
}

/** Nothing is downloaded or installed before the user presses the button. */
function Updates({ choices, save }: ChoiceProps) {
  const id = useId();
  const group = useRef<HTMLDivElement>(null);
  const { update, busy, outcome, look, check, install } = useUpdate();
  const { outcome: looked, run } = useAction();
  // It could not look, or what it found was no good. So this may not be the newest
  // version, and the reason stands in the place of that sentence.
  const isUnknown = update?.state === "none" && outcome !== null;

  useEffect(() => {
    const load = () => void run(look);
    load();
    // Sky-Dev also looks for updates by itself, and the card offers them.
    window.addEventListener("focus", load);
    return () => {
      window.removeEventListener("focus", load);
    };
  }, [run, look]);

  /** The button that was pressed goes away. The keyboard stays where it was. */
  const press = (begin: () => Promise<boolean>) => {
    group.current?.focus({ preventScroll: true });
    void begin();
  };

  return (
    <div
      ref={group}
      role="group"
      aria-labelledby={`${id}-heading`}
      tabIndex={-1}
      className={`${part} outline-none`}
    >
      <h3 id={`${id}-heading`} className="font-medium">
        Updates
      </h3>
      {update && (
        <div className="mt-1 flex min-h-10 flex-wrap items-center gap-x-3 gap-y-2">
          <div className="mr-auto min-w-0">
            <p id={`${id}-sentence`} role="status" className={isUnknown ? bad : undefined}>
              {isUnknown ? outcome.message : sentenceOf(update)}
            </p>
            {update.state === "none" && update.checked !== null && !isUnknown && (
              <LastLooked at={new Date(update.checked * 1000)} />
            )}
          </div>
          {update.state === "none" && (
            <button
              type="button"
              className={quietButton}
              disabled={busy}
              onClick={() => {
                press(check);
              }}
            >
              Look for updates
            </button>
          )}
          {update.state === "downloading" && (
            <Downloaded label={`${id}-sentence`} percent={update.percent} />
          )}
        </div>
      )}
      {update?.state === "ready" && (
        <Ready
          version={update.version}
          notes={update.notes}
          busy={busy}
          onInstall={() => {
            press(() => install(update.version));
          }}
        />
      )}
      <OutcomeText outcome={looked} />
      <OutcomeText outcome={isUnknown ? null : outcome} />
      {update && update.state !== "off" && <Daily choices={choices} save={save} />}
    </div>
  );
}

function LastLooked({ at }: { at: Date }) {
  return (
    <p className={muted}>
      Last looked: <time dateTime={at.toISOString()}>{WHEN.format(at)}</time>
    </p>
  );
}

interface ReadyProps {
  version: string;
  /** What is new, as plain text. */
  notes: string;
  busy: boolean;
  onInstall: () => void;
}

function Ready({ version, notes, busy, onInstall }: ReadyProps) {
  const about = useId();
  return (
    <>
      {notes.trim() !== "" && (
        <section
          aria-label={`What is new in Sky-Dev ${version}`}
          // The keyboard can only scroll what it can reach.
          // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
          tabIndex={0}
          className="mt-1 max-h-56 overflow-y-auto rounded-md border border-neutral-200 p-3 wrap-break-word whitespace-pre-wrap dark:border-neutral-700"
        >
          {notes}
        </section>
      )}
      <button
        type="button"
        className={`${button} mt-3`}
        aria-describedby={about}
        disabled={busy}
        onClick={onInstall}
      >
        Update and restart
      </button>
      <p id={about} className={`mt-1 ${muted}`}>
        Sky-Dev closes for a moment and opens again. Your settings, keys and history stay.
      </p>
    </>
  );
}

function Daily({ choices, save }: ChoiceProps) {
  const about = useId();
  const { outcome, run } = useAction();
  return (
    <>
      <label className="mt-4 flex items-start gap-3">
        <input
          type="checkbox"
          className={`mt-0.5 ${tick}`}
          aria-describedby={about}
          checked={choices?.looksForUpdates ?? false}
          disabled={choices === null}
          onChange={(event) => {
            const looksForUpdates = event.target.checked;
            void run(async () => {
              await save({ looksForUpdates });
              return null;
            });
          }}
        />
        <span className="font-medium">Look for updates once a day</span>
      </label>
      <p id={about} className={`mt-1 pl-7 ${muted}`}>
        Sky-Dev asks GitHub whether there is a newer version. That says nothing about you or your
        tasks. It never updates by itself.
      </p>
      <OutcomeText outcome={outcome} />
    </>
  );
}
