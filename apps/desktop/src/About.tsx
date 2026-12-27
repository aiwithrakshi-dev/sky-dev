import { useEffect, useId, useRef, useState, type Ref } from "react";

import { getAppInfo, type AppInfo, type Choices } from "./ipc";
import { ChoiceSwitch } from "./General";
import { Page, Row as Line, Section } from "./kit";
import { bad, button, card, muted, quietButton } from "./ui";
import { Downloaded, sentenceOf, useUpdate } from "./UpdateNotice";
import { OutcomeText, useAction } from "./useAction";
import { useChoices, type Save } from "./useChoices";

const OS_NAMES: Record<string, string> = { macos: "macOS", windows: "Windows" };

/** The way the user's own system writes a date. */
const WHEN = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

interface ChoiceProps {
  choices: Choices | null;
  save: Save;
}

interface Props {
  /** Opens the page with the licences. The keyboard comes back to it from there. */
  licencesButton: Ref<HTMLButtonElement>;
  onLicences: () => void;
}

/** Which version this is, whether there is a newer one, and what is inside. */
export function About({ licencesButton, onLicences }: Props) {
  const { choices, outcome, save } = useChoices();
  return (
    <Page title="About" about="Which version this is, and what is inside.">
      <OutcomeText outcome={outcome} />
      <section aria-label="About Sky-Dev" className="space-y-4">
        <Updates choices={choices} save={save} />
        <Section label="This version">
          <ThisVersion />
          <Line title="Made by">
            <span className="text-soft">MyDesignNexus</span>
          </Line>
          <Line title="Open-source licences" about="The projects that Sky-Dev is built with">
            <button
              ref={licencesButton}
              type="button"
              className={quietButton}
              aria-label="Open-source licences"
              onClick={onLicences}
            >
              Open
            </button>
          </Line>
        </Section>
      </section>
    </Page>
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
    <dl className="divide-y divide-line [&>*]:py-3 [&>*:first-child]:pt-0 [&>*:last-child]:pb-0">
      <Row label="Version" value={version} />
      <Row label="System" value={`${OS_NAMES[os] ?? os} (${arch})`} />
    </dl>
  );
}

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex justify-between gap-3">
      <dt className="font-medium">{label}</dt>
      <dd className="font-mono text-[13px] text-soft">{value}</dd>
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
      className={`${card} outline-none`}
    >
      <h2 id={`${id}-heading`} className="font-medium">
        Updates
      </h2>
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
          className="mt-1 max-h-56 overflow-y-auto rounded-md border border-line p-3 wrap-break-word whitespace-pre-wrap"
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

const Daily = ({ choices, save }: ChoiceProps) => (
  <div className="mt-3 border-t border-line pt-3">
    <ChoiceSwitch
      option="looksForUpdates"
      label="Look for updates once a day"
      about="Sky-Dev asks GitHub whether there is a newer version. That says nothing about you or your tasks. It never updates by itself."
      choices={choices}
      save={save}
    />
  </div>
);
