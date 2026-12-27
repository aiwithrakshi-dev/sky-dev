import { useCallback, useEffect, useState } from "react";

import {
  getVoiceStatus,
  openPanel,
  setStartsAtLogin,
  startsAtLogin,
  type Appearance,
  type Choices,
  type VoiceStatus,
} from "./ipc";
import { Page, Row, Section, Segmented, Switch, type Option } from "./kit";
import { TalkShortcut } from "./TalkShortcut";
import { button, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";
import { useChoices, type Save } from "./useChoices";

const LOOKS: Option<Appearance>[] = [
  { id: "system", name: "System" },
  { id: "dark", name: "Dark" },
  { id: "light", name: "Light" },
];

/** How Sky-Dev starts, looks and opens. */
export function General({ onWelcome }: { onWelcome: () => void }) {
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
      </Section>
      <Section label="Opening it">
        <Keys />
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
    "keepsCard" | "showsBird" | "learns" | "keepsHistory" | "keepsPictures" | "looksForUpdates";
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
