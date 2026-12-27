import { useState } from "react";

import { field } from "./ui";

interface Props {
  /** What stands before and after the field. */
  before?: string;
  after: string;
  /** For screen readers, if those words do not say it. */
  name?: string;
  /** What is saved. */
  value: number | undefined;
  least: number;
  most: number;
  decimals?: number;
  disabled?: boolean;
  /** Resolves to whether it worked. */
  onSave: (value: number) => Promise<boolean>;
}

/** A number that is saved when the user leaves the field or presses Enter. */
export function NumberField({
  before,
  after,
  name,
  value,
  least,
  most,
  decimals = 0,
  disabled = false,
  onSave,
}: Props) {
  /** `null` while the field shows what is saved. */
  const [typed, setTyped] = useState<string | null>(null);
  const saved = value?.toFixed(decimals) ?? "";

  const finish = async (goesOn: boolean) => {
    if (typed === null) return;
    // An empty field is not a zero.
    const number = typed === "" ? NaN : Number(typed);
    // The core does this too, but one below zero may not even get there.
    const wanted = Math.min(most, Math.max(least, number)).toFixed(decimals);
    const isNew = !Number.isNaN(number) && wanted !== saved;
    const worked = !isNew || (await onSave(Number(wanted)));
    if (worked && !goesOn) setTyped((newer) => (newer === typed ? null : newer));
  };

  return (
    <label className="flex items-center gap-2">
      {before}
      <input
        type="number"
        aria-label={name}
        className={`${field} w-24 text-right tabular-nums disabled:text-neutral-500 dark:disabled:text-neutral-400`}
        min={least}
        max={most}
        // With "any", the arrow keys change it by one, and not by a cent.
        step={decimals === 0 ? 1 : "any"}
        disabled={disabled || value === undefined}
        value={typed ?? saved}
        onChange={(event) => {
          setTyped(event.target.value);
        }}
        onBlur={(event) => {
          // If the whole window has lost the keyboard, the field still has it
          // here. It is saved, but they may come back and go on typing.
          void finish(document.activeElement === event.currentTarget);
        }}
        onKeyDown={(event) => {
          if (event.key === "Enter") void finish(false);
        }}
      />
      {after}
    </label>
  );
}
