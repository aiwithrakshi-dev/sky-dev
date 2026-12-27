import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";

import { holdTalkShortcut, setTalkShortcut, type VoiceStatus } from "./ipc";
import { Key } from "./kit";
import { bad, field, muted, quietButton } from "./ui";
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

interface Props {
  status: VoiceStatus | null;
  /** Asks the core again how things are. */
  load: () => Promise<unknown>;
}

/** The keys that are held down to talk. */
export function TalkShortcut({ status, load }: Props) {
  const [recording, setRecording] = useState(false);
  const { busy, outcome, run } = useAction();
  /** New keys are waited for. The core has let go of the old ones meanwhile. */
  const waiting = useRef(false);
  /** The keyboard goes back to where the user was. */
  const focusBack = useRef(false);
  const keysField = useRef<HTMLInputElement>(null);
  const changeButton = useRef<HTMLButtonElement>(null);
  const hint = useId();

  useEffect(
    () => () => {
      // Whatever happens to this page, the talk shortcut comes back.
      if (waiting.current) void holdTalkShortcut(false).catch(() => undefined);
    },
    [],
  );

  useEffect(() => {
    if (recording) keysField.current?.focus();
    else if (!busy && focusBack.current) {
      focusBack.current = false;
      changeButton.current?.focus();
    }
  }, [recording, busy]);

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

  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          <h3 className="font-medium">Talk shortcut</h3>
          <p id={hint} className={`mt-0.5 text-xs ${muted}`}>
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
            <Keys of={status?.shortcutName ?? ""} />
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
    </>
  );
}

/** "Ctrl+Space", key by key. Read as one text, it is what it was. */
const Keys = ({ of }: { of: string }) => (
  <span className="flex items-center gap-1">
    {of.split("+").map((name, index) => (
      <span key={name} className="flex items-center">
        {index > 0 && <span className="sr-only">+</span>}
        <Key>{name}</Key>
      </span>
    ))}
  </span>
);
