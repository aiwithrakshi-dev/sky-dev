import { openSettings, type Mode } from "./ipc";
import { MODES } from "./modes";
import { muted } from "./ui";

interface Props {
  mode: Mode;
  controlAllowed: boolean;
  onChange: (mode: Mode) => void;
}

export function ModePicker({ mode, controlAllowed, onChange }: Props) {
  return (
    <fieldset className="text-sm">
      <legend className="sr-only">Mode</legend>
      <div className="flex rounded-md border border-neutral-400 p-0.5 dark:border-neutral-500">
        {MODES.map(({ id, name }) => (
          <label
            key={id}
            className="flex-1 rounded-sm px-2 py-1 text-center has-checked:bg-teal-700 has-checked:text-white has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-disabled:text-neutral-500 dark:has-disabled:text-neutral-400"
          >
            <input
              type="radio"
              name="mode"
              value={id}
              className="sr-only"
              checked={mode === id}
              disabled={id === "control" && !controlAllowed}
              onChange={() => {
                onChange(id);
              }}
            />
            {name}
          </label>
        ))}
      </div>
      <p className={`mt-1.5 ${muted}`}>
        {MODES.find(({ id }) => id === mode)?.description}{" "}
        {!controlAllowed && (
          <button type="button" className="underline" onClick={() => void openSettings()}>
            Turn on Control
          </button>
        )}
      </p>
    </fieldset>
  );
}
