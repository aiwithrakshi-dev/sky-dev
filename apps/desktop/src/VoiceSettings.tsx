import { useCallback, useEffect, useId, useRef, useState, type KeyboardEvent } from "react";

import {
  getVoiceStatus,
  holdTalkShortcut,
  setTalkShortcut,
  setVoiceOptions,
  type VoiceStatus,
} from "./ipc";
import { bad, card, field, muted, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";

/** Keys that only count together with another one. */
const MODIFIERS = new Set(["Control", "Shift", "Alt", "AltGraph", "Meta", "OS"]);

/** Windows' own numbers for the keys whose place depends on the keyboard layout. */
const PUNCTUATION = new Map([
  [186, "Semicolon"],
  [187, "Equal"],
  [188, "Comma"],
  [189, "Minus"],
  [190, "Period"],
  [191, "Slash"],
  [192, "Backquote"],
  [219, "BracketLeft"],
  [220, "Backslash"],
  [221, "BracketRight"],
  [222, "Quote"],
]);

/** The name the core knows a key by. */
function keyName(event: KeyboardEvent, byLabel: boolean) {
  if (byLabel) {
    // On Windows this is the system's own number for the key, which is what a
    // shortcut is taken with. Nothing newer says it.
    // eslint-disable-next-line @typescript-eslint/no-deprecated
    const number = event.keyCode;
    const letterOrDigit = (number >= 65 && number <= 90) || (number >= 48 && number <= 57);
    if (letterOrDigit) return String.fromCharCode(number);
    const punctuation = PUNCTUATION.get(number);
    if (punctuation !== undefined) return punctuation;
  }
  // Where the key is on the keyboard.
  return event.code.replace(/^(Key|Digit)(?=.$)/, "");
}

/** What is held down, the way the core reads it: `Ctrl+Alt+J`. */
function pressed(event: KeyboardEvent, byLabel: boolean) {
  const keys = [];
  if (event.ctrlKey) keys.push("Ctrl");
  if (event.altKey) keys.push("Alt");
  if (event.shiftKey) keys.push("Shift");
  if (event.metaKey) keys.push("Super");
  keys.push(keyName(event, byLabel));
  return keys.join("+");
}

/** How the user talks to Sky-Dev: when it listens, and the talk shortcut. */
export function VoiceSettings() {
  const [status, setStatus] = useState<VoiceStatus | null>(null);
  const [recording, setRecording] = useState(false);
  const { busy, outcome, run } = useAction();
  /** New keys are waited for. The core has let go of the old ones meanwhile. */
  const waiting = useRef(false);
  /** The keyboard goes back to where the user was. */
  const focusBack = useRef(false);
  const keysField = useRef<HTMLInputElement>(null);
  const changeButton = useRef<HTMLButtonElement>(null);
  const heading = useId();
  const hint = useId();

  const load = useCallback(async () => {
    setStatus(await getVoiceStatus());
    return null;
  }, []);

  useEffect(() => {
    void run(load);
    return () => {
      // Whatever happens to this page, the talk shortcut comes back.
      if (waiting.current) void holdTalkShortcut(false).catch(() => undefined);
    };
  }, [run, load]);

  useEffect(() => {
    if (recording) keysField.current?.focus();
    else if (!busy && focusBack.current) {
      focusBack.current = false;
      changeButton.current?.focus();
    }
  }, [recording, busy]);

  /** Saves the choices with one of them changed. */
  const choose = (change: Partial<Pick<VoiceStatus, "onOpen" | "whileWorking" | "speaks">>) => {
    if (!status) return;
    const { onOpen, whileWorking, speaks } = { ...status, ...change };
    void run(async () => {
      await setVoiceOptions({ onOpen, whileWorking, speaks });
      return load();
    });
  };

  const record = () =>
    void run(async () => {
      // Otherwise the old keys would start listening, and never get here.
      await holdTalkShortcut(true);
      waiting.current = true;
      setRecording(true);
      return null;
    });

  /** `keys` is `null` if the user gave up. */
  const finish = (keys: string | null) => {
    // Putting the field away takes the keyboard from it, which ends it again.
    if (!waiting.current) return;
    waiting.current = false;
    setRecording(false);
    void run(async () => {
      try {
        if (keys !== null) await setTalkShortcut(keys);
      } finally {
        // Only now, so that the core takes back the keys that are the talk
        // shortcut after the change.
        await holdTalkShortcut(false);
        await load();
      }
      return keys === null ? null : "Saved. Hold these keys while you speak.";
    });
  };

  const read = (event: KeyboardEvent) => {
    // Tab moves on, as it does everywhere.
    if (event.key === "Tab" && !event.ctrlKey && !event.altKey && !event.metaKey) return;
    event.preventDefault();
    if (MODIFIERS.has(event.key)) return;
    focusBack.current = true;
    finish(event.key === "Escape" ? null : pressed(event, status?.keysByLabel ?? false));
  };

  const box = "mt-1 accent-teal-700";
  return (
    <section aria-labelledby={heading} className={`${card} mt-6 text-sm`}>
      <h2 id={heading} className="font-medium">
        Voice
      </h2>
      <p className={`mt-1 ${muted}`}>
        Something has to turn what you say into text. Under Models, download a speech model for this
        computer or choose a Transcriber.
      </p>
      <label className="mt-3 flex items-start gap-3">
        <input
          type="checkbox"
          className={box}
          checked={status?.onOpen ?? false}
          disabled={status === null || busy}
          onChange={(event) => {
            choose({ onOpen: event.target.checked });
          }}
        />
        Listen as soon as the bar opens
      </label>
      <label className="mt-2 flex items-start gap-3">
        <input
          type="checkbox"
          className={box}
          checked={status?.whileWorking ?? false}
          disabled={status === null || busy}
          onChange={(event) => {
            choose({ whileWorking: event.target.checked });
          }}
        />
        Keep listening for “stop”, “pause” and “continue” while Sky-Dev works
      </label>
      <label className="mt-2 flex items-start gap-3">
        <input
          type="checkbox"
          className={box}
          checked={status?.speaks ?? false}
          disabled={status === null || busy}
          onChange={(event) => {
            choose({ speaks: event.target.checked });
          }}
        />
        <span>
          Say answers aloud when you ask by voice
          <span className={`block ${muted}`}>
            With your system’s voice, which sends nothing anywhere. People near you can hear it.
            Whether something is allowed, you still answer with a button.
          </span>
        </span>
      </label>

      <div className="mt-4 flex flex-wrap items-center justify-between gap-3 border-t border-neutral-200 pt-4 dark:border-neutral-700">
        <div className="min-w-0">
          <h3 className="font-medium">Talk shortcut</h3>
          <p id={hint} className={muted}>
            {recording
              ? "Hold Ctrl or Alt and press one more key. Esc cancels."
              : "Hold it while you speak, in any app."}
          </p>
        </div>
        {recording ? (
          <input
            ref={keysField}
            readOnly
            aria-label="New talk shortcut"
            aria-describedby={hint}
            className={`${field} w-48 text-center`}
            value="Press the new keys…"
            onKeyDown={read}
            onBlur={() => {
              finish(null);
            }}
          />
        ) : (
          <div className="flex items-center gap-3">
            <kbd className="rounded-md border border-neutral-300 bg-neutral-50 px-2 py-1 font-sans dark:border-neutral-600 dark:bg-neutral-800">
              {status?.shortcutName}
            </kbd>
            <button
              ref={changeButton}
              type="button"
              className={quietButton}
              aria-label="Change the talk shortcut"
              disabled={status === null || busy}
              onClick={record}
            >
              Change
            </button>
          </div>
        )}
      </div>
      {status?.shortcutProblem != null && (
        <p role="alert" className={`mt-2 ${bad}`}>
          {status.shortcutProblem}
        </p>
      )}
      <OutcomeText outcome={outcome} />
    </section>
  );
}
