import type { Mode } from "./ipc";
import { MODES } from "./modes";
import { muted } from "./ui";

interface Props {
  mode: Mode;
  /** A task keeps the mode it started with. */
  disabled: boolean;
  onChange: (mode: Mode) => void;
}

export function ModePicker({ mode, disabled, onChange }: Props) {
  return (
    <fieldset disabled={disabled}>
      <legend className="sr-only">Mode</legend>
      <div className="flex rounded-full border border-neutral-300 p-0.5 dark:border-neutral-600">
        {MODES.map(({ id, name }) => (
          <label
            key={id}
            className="flex-1 rounded-full px-2 py-1 text-center has-checked:bg-teal-700 has-checked:text-white has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-disabled:opacity-60"
          >
            <input
              type="radio"
              name="mode"
              value={id}
              className="sr-only"
              checked={mode === id}
              onChange={() => {
                onChange(id);
              }}
            />
            {name}
          </label>
        ))}
      </div>
      <p className={`mt-2 ${muted}`}>{MODES.find(({ id }) => id === mode)?.description}</p>
    </fieldset>
  );
}
