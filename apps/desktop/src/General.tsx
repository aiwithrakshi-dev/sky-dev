import { useCallback, useEffect, useId, useState } from "react";

import {
  getAppInfo,
  getVoiceStatus,
  openPanel,
  setStartsAtLogin,
  startsAtLogin,
  type Appearance,
  type Choices,
  type Language,
  type Place,
  type VoiceStatus,
} from "./ipc";
import { Page, Row, Section, Segmented, Switch, type Option } from "./kit";
import { TalkShortcut } from "./TalkShortcut";
import { button, field, quietButton } from "./ui";
import { sentenceOf, useUpdate } from "./UpdateNotice";
import { OutcomeText, useAction } from "./useAction";
import { useChoices, type Save } from "./useChoices";

const LOOKS: Option<Appearance>[] = [
  { id: "system", name: "System" },
  { id: "dark", name: "Dark" },
  { id: "light", name: "Light" },
];

const LANGUAGES: { id: Language; name: string }[] = [
  { id: "english", name: "English" },
  { id: "hindi", name: "Hindi – हिन्दी" },
  { id: "kannada", name: "Kannada – ಕನ್ನಡ" },
];
const PLACES: { id: Place; name: string }[] = [
  { id: "middle", name: "Bottom middle" },
  { id: "right", name: "Bottom right" },
  { id: "left", name: "Bottom left" },
];

interface Props {
  onWelcome: () => void;
  /** Opens the page with the updates. */
  onAbout: () => void;
}

/** How Sky-Dev starts, looks and opens. */
export function General({ onWelcome, onAbout }: Props) {
  const { choices, outcome, save } = useChoices();
  return (
    <Page
      title="General"
      about="How Sky-Dev starts, looks and opens. It keeps running when you close this window: its icon is next to the clock."
      action={
        <button type="button" className={button} onClick={() => void openPanel()}>
          Ask Sky-Dev
        </button>
      }
    >
      <OutcomeText outcome={outcome} />
      <Section label="Start and look">
        <Start />
        <Looks choices={choices} save={save} />
        <ChoiceSelect
          option="language"
          title="Language"
          about="Sky-Dev listens, answers and speaks only in this one"
          options={LANGUAGES}
          choices={choices}
          save={save}
        />
      </Section>
      <Section label="Opening it">
        <Keys />
        <ChoiceSelect
          option="place"
          title="Where it talks with you"
          about="While it works, it is always in a corner"
          options={PLACES}
          choices={choices}
          save={save}
        />
        <ChoiceSwitch
          option="keepsCard"
          label="Keep the card open after a task"
          about="Otherwise it goes by itself, once there was time to read it"
          choices={choices}
          save={save}
        />
        <ChoiceSwitch
          option="showsBird"
          label="Show the kingfisher while it works"
          about="The small bird in the card"
          choices={choices}
          save={save}
        />
      </Section>
      <Section label="Updates">
        <ChoiceSwitch
          option="looksForUpdates"
          label="Look for updates by itself"
          about="Once a day. It asks you before it installs one."
          choices={choices}
          save={save}
        />
        <Version onAbout={onAbout} />
      </Section>
      <Section label="Setting up">
        <Row
          title="The first steps"
          about="Connect your AI provider, then give Sky-Dev its name and its voice"
        >
          <button type="button" className={quietButton} onClick={onWelcome}>
            Go through them
          </button>
        </Row>
      </Section>
    </Page>
  );
}

interface SelectProps<Name extends "language" | "place"> extends PartProps {
  option: Name;
  title: string;
  about: string;
  options: { id: Choices[Name]; name: string }[];
}

/** One of the choices that are a list. */
function ChoiceSelect<Name extends "language" | "place">({
  option,
  title,
  about,
  options,
  choices,
  save,
}: SelectProps<Name>) {
  const id = useId();
  const { outcome, run } = useAction();
  return (
    <Row
      title={<label htmlFor={id}>{title}</label>}
      about={about}
      aboutId={`${id}-about`}
      below={<OutcomeText outcome={outcome} />}
    >
      <select
        id={id}
        aria-describedby={`${id}-about`}
        className={`${field} w-52`}
        disabled={choices === null}
        value={choices?.[option] ?? ""}
        onChange={(event) => {
          const chosen = options.find(({ id }) => id === event.target.value);
          if (!chosen) return;
          void run(async () => {
            await save({ [option]: chosen.id });
            return null;
          });
        }}
      >
        {options.map(({ id, name }) => (
          <option key={id} value={id}>
            {name}
          </option>
        ))}
      </select>
    </Row>
  );
}

const WHEN = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

/** Which version this is, and whether there is a newer one. */
function Version({ onAbout }: { onAbout: () => void }) {
  const [version, setVersion] = useState("");
  const { update, busy, outcome, look, check } = useUpdate();
  const { outcome: looked, run } = useAction();
  useEffect(() => {
    void run(async () => {
      setVersion((await getAppInfo()).version);
      return look();
    });
  }, [run, look]);
  if (!update) return <OutcomeText outcome={looked} />;
  const checked = update.state === "none" ? update.checked : null;
  return (
    <Row
      title={`Sky-Dev ${version}`}
      about={`${sentenceOf(update)}${checked === null ? "" : ` Last looked: ${WHEN.format(checked * 1000)}.`}`}
      below={<OutcomeText outcome={outcome} />}
    >
      {update.state === "none" ? (
        <button type="button" className={quietButton} disabled={busy} onClick={() => void check()}>
          Check now
        </button>
      ) : (
        update.state === "ready" && (
          <button type="button" className={button} onClick={onAbout}>
            See what is new
          </button>
        )
      )}
    </Row>
  );
}

function Start() {
  const [starts, setStarts] = useState<boolean | null>(null);
  const { outcome, run } = useAction();

  const look = useCallback(async () => {
    setStarts(await startsAtLogin());
    return null;
  }, []);
  useEffect(() => {
    const load = () => void run(look);
    load();
    // The system's own settings can change it too.
    window.addEventListener("focus", load);
    return () => {
      window.removeEventListener("focus", load);
    };
  }, [run, look]);

  return (
    <Switch
      label="Start Sky-Dev when I sign in to my computer"
      about="It waits next to the clock until you call it"
      checked={starts ?? false}
      disabled={starts === null}
      onChange={(wanted) =>
        void run(async () => {
          await setStartsAtLogin(wanted);
          return look();
        })
      }
      below={<OutcomeText outcome={outcome} />}
    />
  );
}

interface PartProps {
  choices: Choices | null;
  save: Save;
}

function Looks({ choices, save }: PartProps) {
  const { outcome, run } = useAction();
  return (
    <Row
      title="Appearance"
      about="Follows your system unless you choose"
      below={<OutcomeText outcome={outcome} />}
    >
      <Segmented
        label="Appearance"
        name="appearance"
        options={LOOKS}
        value={choices?.appearance}
        disabled={choices === null}
        onChange={(appearance) =>
          void run(async () => {
            await save({ appearance });
            return null;
          })
        }
      />
    </Row>
  );
}

function Keys() {
  const [status, setStatus] = useState<VoiceStatus | null>(null);
  const { outcome, run } = useAction();
  const load = useCallback(async () => {
    setStatus(await getVoiceStatus());
    return null;
  }, []);
  useEffect(() => {
    void run(load);
  }, [run, load]);
  return (
    <div>
      <TalkShortcut status={status} load={load} />
      <OutcomeText outcome={outcome} />
    </div>
  );
}

interface ChoiceSwitchProps extends PartProps {
  option:
    | "keepsCard"
    | "showsBird"
    | "followsInstructions"
    | "learns"
    | "keepsHistory"
    | "keepsPictures"
    | "looksForUpdates";
  label: string;
  about: string;
}

/** One of the choices that are only on or off. */
export function ChoiceSwitch({ option, label, about, choices, save }: ChoiceSwitchProps) {
  const { outcome, run } = useAction();
  return (
    <Switch
      label={label}
      about={about}
      checked={choices?.[option] ?? false}
      disabled={choices === null}
      onChange={(isOn) =>
        void run(async () => {
          await save({ [option]: isOn });
          return null;
        })
      }
      below={<OutcomeText outcome={outcome} />}
    />
  );
}
