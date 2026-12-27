import { useEffect, useId, useState } from "react";

import { getOpenApps, type Choices, type KnownApp } from "./ipc";
import { button, card, field, muted, quietButton, tick } from "./ui";
import { OutcomeText, useAction } from "./useAction";
import { useChoices, type Save } from "./useChoices";

/** The longer side of a picture, in pixels. */
const SIZES = [
  { size: 1024, name: "Small. Cheapest and fastest." },
  { size: 1280, name: "Normal. Right for most screens." },
  { size: 1568, name: "Sharp. For small text." },
  { size: 1920, name: "Very sharp. Costs most." },
];

/** To people, two programs with one name are one app: the old and the new Outlook. */
const isSame = (one: KnownApp, other: KnownApp) =>
  one.name.toLowerCase() === other.name.toLowerCase();

export function Privacy() {
  const { choices, outcome, save } = useChoices();
  const [open, setOpen] = useState<KnownApp[] | null>(null);
  const { outcome: looked, run } = useAction();

  useEffect(() => {
    const look = () =>
      void run(async () => {
        setOpen(await getOpenApps());
        return null;
      });
    look();
    // They may have opened the app that they want to choose.
    window.addEventListener("focus", look);
    return () => {
      window.removeEventListener("focus", look);
    };
  }, [run]);

  return (
    <>
      <h1 className="text-xl font-semibold">Privacy</h1>
      <p className={`mt-2 text-sm ${muted}`}>
        What Sky-Dev sees goes to your AI provider. Here you choose what it does not see.
      </p>
      <OutcomeText outcome={outcome} />
      <OutcomeText outcome={looked} />
      {choices && (
        <div className="mt-6 space-y-3 text-sm">
          <Sight choices={choices} open={open} save={save} />
          <NeverSeen choices={choices} open={open} save={save} />
          <Pictures choices={choices} save={save} />
        </div>
      )}
    </>
  );
}

interface PartProps {
  choices: Choices;
  /** The apps that have a window open, once it is known. */
  open: KnownApp[] | null;
  save: Save;
}

/** Everything but a few apps, or nothing but one. */
function Sight({ choices, open, save }: PartProps) {
  const heading = useId();
  const about = useId();
  const note = useId();
  const { outcome, run } = useAction();
  /** They want only one app, and have not said yet which. */
  const [choosing, setChoosing] = useState(false);
  const only = choices.onlyApp;
  const isOnlyOne = choosing || only !== null;
  const isAlsoHidden = only !== null && choices.hiddenApps.some((app) => isSame(app, only));
  // The one that is saved may not be open now.
  const apps = only ? [only, ...(open ?? []).filter((app) => !isSame(app, only))] : open;

  const keep = (onlyApp: KnownApp | null) =>
    void run(async () => {
      await save({ onlyApp });
      return null;
    });

  return (
    <section aria-labelledby={heading} className={card}>
      <h2 id={heading} className="font-medium">
        What Sky-Dev may see
      </h2>
      <div role="radiogroup" aria-labelledby={heading} className="mt-2 space-y-2.5">
        <label className="flex items-center gap-3">
          <input
            type="radio"
            name="sight"
            className={tick}
            checked={!isOnlyOne}
            onChange={() => {
              setChoosing(false);
              if (only) keep(null);
            }}
          />
          Everything except the apps below
        </label>
        <div>
          <label className="flex items-center gap-3">
            <input
              type="radio"
              name="sight"
              className={tick}
              aria-describedby={about}
              checked={isOnlyOne}
              onChange={() => {
                setChoosing(true);
              }}
            />
            Only one app
          </label>
          <p id={about} className={`pl-7 ${muted}`}>
            In all pictures everything else is black, and Sky-Dev is not told what it is.
          </p>
        </div>
      </div>
      {isOnlyOne && (
        <div className="mt-3 pl-7">
          <AppSelect
            label="The app that Sky-Dev may see"
            about={note}
            apps={apps}
            chosen={only}
            onChoose={keep}
          />
          <p id={note} className={`mt-1 empty:hidden ${muted}`}>
            {!only && "Nothing changes until you choose an app."}
            {isAlsoHidden &&
              `${only.name} is also on the list below, so Sky-Dev sees nothing at all.`}
          </p>
        </div>
      )}
      <OutcomeText outcome={outcome} />
    </section>
  );
}

function NeverSeen({ choices, open, save }: PartProps) {
  const heading = useId();
  const spelling = useId();
  const { busy, outcome, run } = useAction();
  const [picked, setPicked] = useState<KnownApp | null>(null);
  const [typed, setTyped] = useState("");
  const { hiddenApps } = choices;
  const isHidden = (app: KnownApp) => hiddenApps.some((other) => isSame(app, other));
  const others = open?.filter((app) => !isHidden(app)) ?? null;
  // It may have been closed since, or be on the list by now.
  const chosen = others?.find(({ id }) => id === picked?.id) ?? null;

  const add = (app: KnownApp) =>
    run(async () => {
      const isKnown = `${app.name} is already on the list.`;
      if (isHidden(app)) return isKnown;
      const saved = await save({ hiddenApps: [...hiddenApps, app] });
      // By now it has the name that people know, whatever was typed.
      const added = saved.hiddenApps.find((other) => !isHidden(other));
      if (!added) return isKnown;
      return open?.some((other) => isSame(added, other))
        ? `${added.name} is on the list now.`
        : `${added.name} is on the list now, but no app with this name is open. To be sure, open it: if it is still offered above, choose it there.`;
    });
  const remove = (app: KnownApp) =>
    void run(async () => {
      await save({ hiddenApps: hiddenApps.filter(({ id }) => id !== app.id) });
      return `${app.name} is no longer on the list.`;
    });

  return (
    <section aria-labelledby={heading} className={card}>
      <h2 id={heading} className="font-medium">
        Apps that are never seen
      </h2>
      <p className={`mt-1 ${muted}`}>
        Their windows are black in all pictures. Password managers are always left out as well.
      </p>
      {hiddenApps.length === 0 ? (
        <p className="mt-3">You have not added any app.</p>
      ) : (
        <ul className="mt-2 divide-y divide-neutral-200 dark:divide-neutral-700">
          {hiddenApps.map((app) => (
            <li key={app.id} className="flex items-center justify-between gap-3 py-2">
              <span className="min-w-0 wrap-break-word">{app.name}</span>
              <button
                type="button"
                className={quietButton}
                aria-label={`Remove ${app.name}`}
                disabled={busy}
                onClick={() => {
                  remove(app);
                }}
              >
                Remove
              </button>
            </li>
          ))}
        </ul>
      )}
      <form
        className="mt-3 flex flex-wrap items-end gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          if (chosen)
            void add(chosen).then((worked) => {
              if (worked) setPicked(null);
            });
        }}
      >
        <AppSelect label="Add an app" apps={others} chosen={chosen} onChoose={setPicked} />
        <button
          type="submit"
          className={button}
          aria-label="Add the app that you have chosen"
          disabled={chosen === null || busy}
        >
          Add
        </button>
      </form>
      <form
        className="mt-3 flex flex-wrap items-end gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          const name = typed.trim();
          void add({ id: name, name }).then((worked) => {
            if (worked) setTyped((newer) => (newer === typed ? "" : newer));
          });
        }}
      >
        <label className="min-w-0 flex-1">
          An app that is not open
          <input
            className={`${field} mt-1 block w-full`}
            aria-describedby={spelling}
            spellCheck={false}
            value={typed}
            onChange={(event) => {
              setTyped(event.target.value);
            }}
          />
        </label>
        <button
          type="submit"
          className={button}
          aria-label="Add the app that you have typed"
          disabled={typed.trim() === "" || busy}
        >
          Add
        </button>
      </form>
      <p id={spelling} className={`mt-1 ${muted}`}>
        Write the name exactly as the app shows it.
      </p>
      <OutcomeText outcome={outcome} />
    </section>
  );
}

interface SelectProps {
  label: string;
  /** The id of what else there is to say about it. */
  about?: string;
  apps: KnownApp[] | null;
  chosen: KnownApp | null;
  onChoose: (app: KnownApp) => void;
}

function AppSelect({ label, about, apps, chosen, onChoose }: SelectProps) {
  return (
    <label className="block min-w-0 flex-1">
      {label}
      <select
        aria-describedby={about}
        className={`${field} mt-1 block w-full`}
        value={chosen?.id ?? ""}
        onChange={(event) => {
          const app = apps?.find(({ id }) => id === event.target.value);
          if (app) onChoose(app);
        }}
      >
        <option value="" disabled>
          {apps?.length === 0 ? "No other app is open" : "Choose an app"}
        </option>
        {apps?.map(({ id, name }) => (
          <option key={id} value={id}>
            {name}
          </option>
        ))}
      </select>
    </label>
  );
}

function Pictures({ choices, save }: Pick<PartProps, "choices" | "save">) {
  const heading = useId();
  const { outcome, run } = useAction();
  return (
    <section aria-labelledby={heading} className={card}>
      <h2 id={heading} className="font-medium">
        Pictures
      </h2>
      <label className="mt-2 block">
        How sharp the pictures are that a model gets
        <select
          className={`${field} mt-1 block w-full`}
          value={choices.pictureSize}
          onChange={(event) => {
            const pictureSize = Number(event.target.value);
            void run(async () => {
              await save({ pictureSize });
              return null;
            });
          }}
        >
          {SIZES.map(({ size, name }) => (
            <option key={size} value={size}>
              {name}
            </option>
          ))}
        </select>
      </label>
      <p className={`mt-1 ${muted}`}>Sharper pictures cost more tokens.</p>
      <OutcomeText outcome={outcome} />
    </section>
  );
}
