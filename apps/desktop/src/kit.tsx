import type { LucideIcon } from "lucide-react";
import { useId, type ReactNode, type Ref } from "react";

import { card, muted, rows, tick } from "./ui";

// The pieces that all pages are made of. They have the names that they have in the design.

/** Each hue means one thing, everywhere. */
export type Hue = "orange" | "pink" | "violet" | "indigo" | "sky" | "emerald" | "amber" | "red";

const TINTS: Record<Hue, string> = {
  orange: "border-orange-line bg-orange-bg text-orange-ink",
  pink: "border-pink-line bg-pink-bg text-pink-ink",
  violet: "border-violet-line bg-violet-bg text-violet-ink",
  indigo: "border-indigo-line bg-indigo-bg text-indigo-ink",
  sky: "border-sky-line bg-sky-bg text-sky-ink",
  emerald: "border-emerald-line bg-emerald-bg text-emerald-ink",
  amber: "border-amber-line bg-amber-bg text-amber-ink",
  red: "border-red-line bg-red-bg text-red-ink",
};
export const SOLID: Record<Hue, string> = {
  orange: "bg-orange-solid",
  pink: "bg-pink-solid",
  violet: "bg-violet-solid",
  indigo: "bg-indigo-solid",
  sky: "bg-sky-solid",
  emerald: "bg-emerald-solid",
  amber: "bg-amber-solid",
  red: "bg-red-solid",
};

interface ChipProps {
  hue: Hue;
  /** Without one it gets a dot. */
  icon?: LucideIcon;
  /** Stands in the place of the dot. */
  sign?: ReactNode;
  children: ReactNode;
}

/** A state in one or two words. */
export const Chip = ({ hue, icon: Sign, sign, children }: ChipProps) => (
  <span
    className={`inline-flex h-6 shrink-0 items-center gap-1.5 rounded-full border px-2 text-xs font-medium ${TINTS[hue]}`}
  >
    {Sign ? (
      <Sign aria-hidden="true" className="size-3" />
    ) : (
      (sign ?? <span aria-hidden="true" className={`size-1.5 rounded-full ${SOLID[hue]}`} />)
    )}
    {children}
  </span>
);

/** A sign on a coloured square. What is beside it says what it means. */
export const Tile = ({
  hue,
  icon: Sign,
  small = false,
}: {
  hue: Hue;
  icon: LucideIcon;
  small?: boolean;
}) => (
  <span
    aria-hidden="true"
    className={`grid shrink-0 place-items-center border ${small ? "size-8 rounded-[10px]" : "size-10 rounded-xl"} ${TINTS[hue]}`}
  >
    <Sign className={small ? "size-4" : "size-[18px]"} />
  </span>
);

export const Key = ({ children }: { children: ReactNode }) => (
  <kbd className="inline-flex h-5 min-w-[22px] items-center justify-center rounded-md border border-line bg-hover px-1.5 font-mono text-[11px] text-soft">
    {children}
  </kbd>
);

interface PageProps {
  title: string;
  about?: ReactNode;
  /** Stands at the other end of the title. */
  action?: ReactNode;
  children: ReactNode;
}

export const Page = ({ title, about, action, children }: PageProps) => (
  <div className="space-y-4 text-sm">
    <header className="flex flex-wrap items-end justify-between gap-3">
      <div className="min-w-0 flex-1">
        <h1 className="text-2xl/8 font-semibold tracking-[-0.01em]">{title}</h1>
        {about && <p className="mt-1 text-soft">{about}</p>}
      </div>
      {action}
    </header>
    {children}
  </div>
);

interface SectionProps {
  title?: string;
  /** For screen readers, if there is no title. */
  label?: string;
  about?: ReactNode;
  action?: ReactNode;
  headingRef?: Ref<HTMLHeadingElement>;
  children?: ReactNode;
}

/** A card with rows in it. */
export function Section({ title, label, about, action, headingRef, children }: SectionProps) {
  const id = useId();
  return (
    <section
      aria-label={title === undefined ? label : undefined}
      aria-labelledby={title === undefined ? undefined : id}
      className={card}
    >
      {(title !== undefined || action) && (
        <div className="mb-3 flex min-h-8 flex-wrap items-center justify-between gap-3">
          {title !== undefined && (
            <div className="min-w-0 flex-1">
              <h2
                id={id}
                ref={headingRef}
                tabIndex={headingRef ? -1 : undefined}
                className="font-medium outline-none"
              >
                {title}
              </h2>
              {about && <p className={`mt-0.5 text-xs ${muted}`}>{about}</p>}
            </div>
          )}
          {action}
        </div>
      )}
      <div className={rows}>{children}</div>
    </section>
  );
}

interface RowProps {
  title: ReactNode;
  about?: ReactNode;
  aboutId?: string;
  /** What stands at the other end. */
  children?: ReactNode;
  /** Stands below, over the whole width. */
  below?: ReactNode;
}

export const Row = ({ title, about, aboutId, children, below }: RowProps) => (
  <div>
    <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
      <div className="min-w-48 flex-1">
        <p className="font-medium">{title}</p>
        {about && (
          <p id={aboutId} className={`mt-0.5 text-xs ${muted}`}>
            {about}
          </p>
        )}
      </div>
      {children !== undefined && (
        <div className="flex flex-wrap items-center gap-2">{children}</div>
      )}
    </div>
    {below}
  </div>
);

interface SwitchProps {
  label: ReactNode;
  about?: ReactNode;
  checked: boolean;
  disabled?: boolean;
  onChange: (isOn: boolean) => void;
  below?: ReactNode;
}

export function Switch({ label, about, checked, disabled, onChange, below }: SwitchProps) {
  const id = useId();
  return (
    <div>
      <label className="flex cursor-pointer items-center gap-4">
        <span className="min-w-0 flex-1 font-medium">{label}</span>
        <input
          type="checkbox"
          className={tick}
          aria-describedby={about ? id : undefined}
          checked={checked}
          disabled={disabled}
          onChange={(event) => {
            onChange(event.target.checked);
          }}
        />
      </label>
      {about && (
        <p id={id} className={`mt-0.5 pr-14 text-xs ${muted}`}>
          {about}
        </p>
      )}
      {below}
    </div>
  );
}

export interface Option<T> {
  id: T;
  name: string;
  icon?: LucideIcon;
  /** Of the icon, while it is chosen. */
  tint?: string;
  /** The language of the name, if it is not English. */
  lang?: string;
  /** The same in English, for screen readers. */
  also?: string;
}

interface ChoiceProps<T> {
  /** The name of the whole group for screen readers. */
  label: string;
  describedBy?: string | undefined;
  name: string;
  options: readonly Option<T>[];
  value: T | null | undefined;
  disabled?: boolean;
  onChange: (value: T) => void;
}

/** A few choices beside each other, of which one is in use. */
export function Segmented<T extends string>({
  label,
  describedBy,
  name,
  options,
  value,
  disabled = false,
  onChange,
}: ChoiceProps<T>) {
  return (
    <div
      role="radiogroup"
      aria-label={label}
      aria-describedby={describedBy}
      className="flex flex-wrap gap-0.5 rounded-[10px] border border-line bg-subtle p-[3px]"
    >
      {options.map(({ id, name: text, icon: Sign, tint, lang, also }) => (
        <label
          key={id}
          className="relative flex h-7 cursor-pointer items-center gap-1.5 rounded-lg border border-transparent px-3 text-xs font-medium text-soft hover:text-ink has-checked:border-line has-checked:bg-surface has-checked:text-ink has-disabled:cursor-default has-disabled:opacity-60 has-focus-visible:outline-2 has-focus-visible:outline-focus forced-colors:has-checked:outline-2"
        >
          <input
            type="radio"
            name={name}
            // It lies over all of its label, so that every way of clicking finds it.
            className="absolute inset-0 size-full cursor-pointer appearance-none opacity-0"
            checked={value === id}
            disabled={disabled}
            onChange={() => {
              onChange(id);
            }}
          />
          {Sign && (
            <Sign aria-hidden="true" className={`size-3.5 ${value === id && tint ? tint : ""}`} />
          )}
          <span>
            <span lang={lang}>{text}</span>
            {also !== undefined && " "}
            {also !== undefined && <span className="sr-only">{also}</span>}
          </span>
        </label>
      ))}
    </div>
  );
}

/** A page with nothing on it yet, and what helps. */
export const Empty = ({
  hue,
  icon,
  title,
  about,
  children,
}: {
  hue: Hue;
  icon: LucideIcon;
  title: string;
  about: string;
  children?: ReactNode;
}) => (
  <div className={`${card} flex flex-col items-center gap-3 px-6 py-12 text-center`}>
    <Tile hue={hue} icon={icon} />
    <p className="text-lg font-medium">{title}</p>
    <p className="text-soft">{about}</p>
    {children}
  </div>
);

/** How much of something there is. The words beside it say it as well. */
export const Bar = ({ part, className = "rainbow-line" }: { part: number; className?: string }) => (
  <div aria-hidden="true" className="h-1 overflow-hidden rounded-full bg-hover">
    <div
      className={`h-full rounded-full ${className}`}
      style={{ width: `${(100 * Math.min(1, Math.max(0, part))).toFixed(1)}%` }}
    />
  </div>
);
