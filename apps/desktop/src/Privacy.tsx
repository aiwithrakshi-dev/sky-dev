import { EyeOff, Plus, X } from "lucide-react";
import { useEffect, useId, useState, type ReactNode } from "react";

import { ChoiceSwitch } from "./General";
import { EraseHistory } from "./History";
import { getOpenApps, type Choices, type KnownApp } from "./ipc";
import { Chip, Page, Row, Section, Switch } from "./kit";
import { button, field, iconButton, muted, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";
import { useChoices, type Save } from "./useChoices";

/** The longer side of a picture, in pixels. */
const SIZES = [
  { size: 1024, name: "1024 px, cheapest" },
  { size: 1280, name: "1280 px, recommended" },
  { size: 1568, name: "1568 px, for small text" },
  { size: 1920, name: "1920 px, costs most" },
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
    <Page
      title="Privacy"
      about="What Sky-Dev sees goes to your AI provider. Here you choose what it does not see."
    >
      <OutcomeText outcome={outcome} />
      <OutcomeText outcome={looked} />
      {choices && (
        <div className="space-y-4">
          <Sight choices={choices} open={open} save={save} />
          <NeverSeen choices={choices} open={open} save={save} />
          <Section label="What is kept">
            <ChoiceSwitch
              option="keepsPictures"
              label="Keep the pictures of each task, to find mistakes"
              about="Off at first. They show what was on your screen, and stay on this computer."
              choices={choices}
              save={save}
            />
            <EraseHistory />
          </Section>
        </div>
      )}
    </Page>
  );
}

interface PartProps {
  choices: Choices;
  /** The apps that have a window open, once it is known. */
  open: KnownApp[] | null;
  save: Save;
}

/** Private mode: nothing but one app. And how large the pictures are. */
function Sight({ choices, open, save }: PartProps) {
  const size = useId();
  const { outcome, run } = useAction();
  /** They want only one app, and have not said yet which. */
  const [choosing, setChoosing] = useState(false);
  const { onlyApp: only, lastOnlyApp: last } = choices;
  const isPrivate = choosing || only !== null;
  const isAlsoHidden = only !== null && choices.hiddenApps.some((app) => isSame(app, only));
  // The one that is saved may not be open now.
  const known = only ?? last;
  const apps = known ? [known, ...(open ?? []).filter((app) => !isSame(app, known))] : open;

  const keep = (change: Partial<Choices>) =>
    void run(async () => {
      await save(change);
      return null;
    });

  return (
    <Section label="What Sky-Dev may see">
      <Switch
        label="Private mode"
        about="Sky-Dev sees only the windows of one app. In all pictures everything else is black, and it is not told what it is."
        checked={isPrivate}
        onChange={(isOn) => {
          setChoosing(isOn && last === null);
          if (isOn ? last !== null : only !== null) keep({ onlyApp: isOn ? last : null });
        }}
      />
      <Row
        title="App to see"
        about={
          isAlsoHidden
            ? `${only.name} is also on the list below, so Sky-Dev sees nothing at all.`
            : isPrivate && only === null
              ? "Nothing changes until you choose an app"
              : "Used while private mode is on. Open the app to find it here."
        }
        below={<OutcomeText outcome={outcome} />}
      >
        <AppSelect
          label="The app that Sky-Dev may see"
          apps={apps}
          chosen={only ?? last}
          disabled={!isPrivate}
          onChoose={(onlyApp) => {
            setChoosing(false);
            keep({ onlyApp });
          }}
        />
      </Row>
      <Row
        title={<label htmlFor={size}>Picture size</label>}
        about="Smaller is faster and cheaper. Sharper is better for small text."
      >
        <select
          id={size}
          className={`${field} w-60`}
          value={choices.pictureSize}
          onChange={(event) => {
            keep({ pictureSize: Number(event.target.value) });
          }}
        >
          {SIZES.map(({ size, name }) => (
            <option key={size} value={size}>
              {name}
            </option>
          ))}
        </select>
      </Row>
    </Section>
  );
}

function NeverSeen({ choices, open, save }: PartProps) {
  const spelling = useId();
  const { busy, outcome, run } = useAction();
  const [picked, setPicked] = useState<KnownApp | null>(null);
  const [typed, setTyped] = useState("");
  const [isAdding, setIsAdding] = useState(false);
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
    <Section
      title="Always hidden apps"
      about="Their windows are black in every picture, before it leaves your computer"
      action={
        <button
          type="button"
          className={quietButton}
          aria-expanded={isAdding}
          onClick={() => {
            setIsAdding(!isAdding);
          }}
        >
          {isAdding ? (
            "Close"
          ) : (
            <>
              <Plus aria-hidden="true" className="size-4" />
              Add an app
            </>
          )}
        </button>
      }
    >
      {isAdding && (
        <div className="space-y-3">
          <form
            className="flex flex-wrap items-end gap-2"
            onSubmit={(event) => {
              event.preventDefault();
              if (chosen)
                void add(chosen).then((worked) => {
                  if (worked) setPicked(null);
                });
            }}
          >
            <div className="min-w-0 flex-1 text-xs font-medium">
              <span aria-hidden="true">An app that is open</span>
              <AppSelect
                label="An app that is open"
                apps={others}
                chosen={chosen}
                onChoose={setPicked}
              />
            </div>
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
            className="flex flex-wrap items-end gap-2"
            onSubmit={(event) => {
              event.preventDefault();
              const name = typed.trim();
              void add({ id: name, name }).then((worked) => {
                if (worked) setTyped((newer) => (newer === typed ? "" : newer));
              });
            }}
          >
            <label className="min-w-0 flex-1 text-xs font-medium">
              An app that is not open
              <input
                className={`${field} mt-1 block w-full font-normal`}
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
          <p id={spelling} className={`text-xs ${muted}`}>
            Write the name exactly as the app shows it.
          </p>
        </div>
      )}
      <Hidden name="Password managers" about="1Password, Bitwarden, KeePass and others" />
      {hiddenApps.map((app) => (
        <Hidden key={app.id} name={app.name}>
          <button
            type="button"
            className={iconButton}
            title="Remove"
            aria-label={`Remove ${app.name}`}
            disabled={busy}
            onClick={() => {
              remove(app);
            }}
          >
            <X aria-hidden="true" className="size-4" />
          </button>
        </Hidden>
      ))}
      <OutcomeText outcome={outcome} />
    </Section>
  );
}

interface HiddenProps {
  name: string;
  about?: string;
  /** What can be done about it. Those that are always hidden have nothing. */
  children?: ReactNode;
}

const Hidden = ({ name, about, children }: HiddenProps) => (
  <div className="flex min-h-8 items-center gap-3">
    <EyeOff aria-hidden="true" className="size-4 shrink-0 text-faint" />
    <p className="min-w-0 flex-1 font-medium wrap-break-word">
      {name}
      {about !== undefined && <span className={`ml-2 text-xs font-normal ${muted}`}>{about}</span>}
    </p>
    <Chip hue="violet">Hidden</Chip>
    {children ?? <span className="w-8" />}
  </div>
);

interface SelectProps {
  label: string;
  apps: KnownApp[] | null;
  chosen: KnownApp | null;
  disabled?: boolean;
  onChoose: (app: KnownApp) => void;
}

const AppSelect = ({ label, apps, chosen, disabled = false, onChoose }: SelectProps) => (
  <select
    aria-label={label}
    className={`${field} mt-1 block w-60 max-w-full font-normal`}
    disabled={disabled}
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
);
