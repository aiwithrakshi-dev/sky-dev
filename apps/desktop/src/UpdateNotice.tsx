import { useCallback, useEffect, useId, useState } from "react";

import { checkForUpdate, getUpdate, installUpdate, putOffUpdate, type Update } from "./ipc";
import { button, muted, quietButton, sheet } from "./ui";
import { OutcomeText, useAction } from "./useAction";

/** How often it looks how far something is. */
const LOOK_EVERY_MS = 1000;

/** What is known about a newer version, and what can be done about it. */
export function useUpdate() {
  const [update, setUpdate] = useState<Update | null>(null);
  const { busy, outcome, run } = useAction();

  const look = useCallback(async () => {
    setUpdate(await getUpdate());
    return null;
  }, []);

  const state = update?.state;
  const follow = busy || state === "checking" || state === "downloading" || state === "installing";
  useEffect(() => {
    if (!follow) return;
    const timer = setInterval(() => {
      // The next look comes in a moment.
      look().catch(() => undefined);
    }, LOOK_EVERY_MS);
    return () => {
      clearInterval(timer);
    };
  }, [follow, look]);

  /** Shows at once what begins, and in the end what came of it. */
  const begin = (first: Update, work: () => Promise<unknown>) =>
    run(async () => {
      setUpdate(first);
      try {
        await work();
      } finally {
        await look();
      }
      return null;
    });

  return {
    update,
    busy,
    outcome,
    run,
    look,
    check: () => begin({ state: "checking" }, checkForUpdate),
    install: (version: string) =>
      begin({ state: "downloading", version, percent: null }, installUpdate),
  };
}

/** The same words in the card and in the settings. */
export function sentenceOf(update: Update) {
  switch (update.state) {
    case "off":
      return "This copy of Sky-Dev cannot update itself. Get new versions from the place where you found this one.";
    case "none":
      if (update.refused) {
        return "Sky-Dev has refused a newer version, because its signature is wrong.";
      }
      return update.checked === null
        ? "Sky-Dev has not looked for a newer version yet."
        : "You have the newest version.";
    case "checking":
      return "Looking for a newer version…";
    case "ready":
      return `Sky-Dev ${update.version} is ready.`;
    case "downloading":
      return `Downloading Sky-Dev ${update.version}…`;
    case "installing":
      return "Sky-Dev closes now and opens again by itself.";
  }
}

interface DownloadedProps {
  /** The id of the sentence that says what is downloaded. */
  label: string;
  percent: number | null;
}

/** How much of the download is there. It pulses while nobody can say. */
export function Downloaded({ label, percent }: DownloadedProps) {
  return (
    <>
      <progress
        className="h-2 min-w-24 flex-1 appearance-none overflow-hidden rounded-full indeterminate:motion-safe:animate-pulse [&::-webkit-progress-bar]:bg-neutral-200 [&::-webkit-progress-value]:bg-teal-700 dark:[&::-webkit-progress-bar]:bg-neutral-700 dark:[&::-webkit-progress-value]:bg-teal-500"
        aria-labelledby={label}
        max={100}
        value={percent ?? undefined}
      />
      {/* Screen readers already get it from the element above. */}
      <span aria-hidden="true" className={`w-9 text-right tabular-nums ${muted}`}>
        {percent !== null && `${percent.toString()}%`}
      </span>
    </>
  );
}

interface Props {
  /** The version to offer. `null` if there is none, or if something else is there. */
  version: string | null;
  /** A button was pressed and goes away. The keyboard needs another place. */
  onPress: () => void;
  /** Asks the core again what there is to offer. */
  onChange: () => Promise<unknown>;
}

/**
 * Offers a newer version, in one line. A task may take its place while the update
 * is downloaded. So it stays in the page, and still knows later what came of it.
 */
export function UpdateNotice({ version, onPress, onChange }: Props) {
  const sentence = useId();
  const { update, busy, outcome, run, install } = useUpdate();
  const isOnItsWay = update?.state === "downloading" || update?.state === "installing";
  // It was no good, so the core has forgotten it. Only the reason is left to say.
  const isDropped = update?.state === "none" && outcome !== null;

  return (
    // Always there, so that screen readers say when it offers something.
    <div role="status">
      {(version !== null || isDropped) && (
        <section aria-label="Update" className={isDropped ? `${sheet} pt-1` : sheet}>
          {version !== null && !isDropped && (
            <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
              <p id={sentence} className="mr-auto min-w-0">
                {sentenceOf(isOnItsWay ? update : { state: "ready", version, notes: "" })}
              </p>
              {update?.state === "downloading" && (
                <Downloaded label={sentence} percent={update.percent} />
              )}
              {!isOnItsWay && (
                <div className="flex gap-2">
                  <button
                    type="button"
                    className={button}
                    disabled={busy}
                    onClick={() => {
                      onPress();
                      void install(version).then((worked) => (worked ? null : onChange()));
                    }}
                  >
                    Update
                  </button>
                  <button
                    type="button"
                    className={quietButton}
                    disabled={busy}
                    onClick={() => {
                      onPress();
                      void run(async () => {
                        await putOffUpdate();
                        await onChange();
                        return null;
                      });
                    }}
                  >
                    Later
                  </button>
                </div>
              )}
            </div>
          )}
          <OutcomeText outcome={outcome} />
          {isDropped && (
            <button
              type="button"
              className={`${quietButton} mt-3`}
              onClick={() => {
                onPress();
                void run(() => Promise.resolve(null));
              }}
            >
              OK
            </button>
          )}
        </section>
      )}
    </div>
  );
}
