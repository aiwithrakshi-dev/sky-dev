import { useEffect, useState } from "react";

import {
  allowControl,
  allowMicrophone,
  getPreferences,
  setAsks,
  setCaution,
  type Asks,
  type Caution,
  type Choices,
  type Pace,
  type Preferences,
} from "./ipc";
import { Chip, Key, Page, Row, Section, Segmented, Switch, type Option } from "./kit";
import { ModePicker } from "./ModePicker";
import { NumberField } from "./NumberField";
import { LISTENS_FOR_NAME } from "./speech";
import { dot, muted } from "./ui";
import { OutcomeText, useAction } from "./useAction";
import { useChoices, type Save } from "./useChoices";

const LEVELS: { id: Caution; name: string; description: string }[] = [
  {
    id: "essentials",
    name: "Only essentials",
    description:
      "Paying, signing in, shutting down the computer, switching off what protects it, and deleting something for good. Everything else happens without a question.",
  },
  {
    id: "dangerous",
    name: "Before sensitive steps",
    description:
      "The same, and also before every deletion, before sending, before running a command and before changing the system.",
  },
  {
    id: "always",
    name: "Before every risky step",
    description:
      "Also before closing something, saving over a file or opening a terminal, and before buttons such as OK, Yes or Continue.",
  },
  {
    id: "never",
    name: "Never, except for payments",
    description:
      "Sky-Dev does everything else without asking. A mistake, or a web page that tricks it, can then cost you files or reach other people. And anybody who can speak to Sky-Dev can have it do everything.",
  },
];

/** What it can ask about besides the essentials. */
const QUESTIONS: { id: keyof Asks | null; name: string; about: string }[] = [
  { id: null, name: "Payments", about: "Always on. Sky-Dev never pays without your OK." },
  { id: null, name: "Passwords and codes", about: "Always on. You type them yourself." },
  { id: "send", name: "Sending", about: "Messages, emails, posts and forms" },
  { id: "delete", name: "Deleting", about: "Also what only goes to the trash" },
  { id: "close", name: "Closing apps or tabs", about: "Something that is not saved could be lost" },
  { id: "shell", name: "Running commands", about: "In a terminal or the Run window" },
];

/** At the other levels, the switches show what is asked about anyway. */
function isAsked(id: keyof Asks | null, preferences: Preferences | null) {
  if (id === null || preferences?.caution === "always") return true;
  if (preferences?.caution === "dangerous") return id !== "close";
  return preferences?.caution === "essentials" && preferences.asks[id];
}

const PACES: (Option<Pace> & { description: string })[] = [
  {
    id: "careful",
    name: "Careful",
    description: "One step at a time, with a pause before each one, so that you can follow",
  },
  {
    id: "normal",
    name: "Normal",
    description: "A short wait after each step. Good for most tasks.",
  },
  { id: "fast", name: "Fast", description: "As quick as the apps allow. Harder to follow." },
];

/** What Sky-Dev may do, how it works, and when it asks first. */
export function Safety() {
  const { choices, outcome, save } = useChoices();
  return (
    <Page
      title="Modes & safety"
      about="Choose how much Sky-Dev may do, and what it must ask first."
    >
      <OutcomeText outcome={outcome} />
      <Section title="How Sky-Dev works">
        <ModePicker />
        <Speed choices={choices} save={save} />
        <Limits choices={choices} save={save} />
      </Section>
      <Access />
      <Section label="Stopping it">
        <Row title="Stop everything" about="Works in every mode and in any app">
          <Key>Esc</Key>
          <Key>Esc</Key>
        </Row>
      </Section>
    </Page>
  );
}

/** What it may do, and when it asks first. */
function Access() {
  const [preferences, setPreferences] = useState<Preferences | null>(null);
  const { busy, outcome, run } = useAction();

  useEffect(() => {
    const load = () =>
      void run(async () => {
        setPreferences(await getPreferences());
        return null;
      });
    load();
    // The permission is also given in the card of the agent.
    window.addEventListener("focus", load);
    return () => {
      window.removeEventListener("focus", load);
    };
  }, [run]);

  const change = (save: () => Promise<unknown>) =>
    void run(async () => {
      await save();
      setPreferences(await getPreferences());
      return null;
    });

  return (
    <>
      <Section title="What it may do">
        <Switch
          label="Sky-Dev may see my screen and use my mouse and keyboard"
          about="You allow this once. While it works, Sky-Dev sends what it sees to your AI provider. Use the mouse or keyboard to pause it, or press Esc twice to stop it. It can make mistakes, so stay at the computer."
          checked={preferences?.allowed ?? false}
          disabled={preferences === null || busy}
          onChange={(allowed) => {
            change(() => allowControl(allowed));
          }}
        />
        <Switch
          label="Sky-Dev may listen through my microphone"
          about={`It listens while it is open, while it works on a task and while you hold the talk shortcut. ${LISTENS_FOR_NAME} Under Voice you see who turns what you say into text: this computer, which keeps the sound to itself, or a provider, which gets it. Sky-Dev does not store the sound.`}
          checked={preferences?.hears ?? false}
          // There is nothing to say to a Sky-Dev that may not do anything.
          disabled={!preferences?.allowed || busy}
          onChange={(allowed) => {
            change(() => allowMicrophone(allowed));
          }}
        />
      </Section>
      <Section title="Sky-Dev asks me first" action={<Chip hue="amber">No answer means no</Chip>}>
        <div role="radiogroup" aria-label="Sky-Dev asks me first" className="space-y-3">
          {LEVELS.map(({ id, name, description }) => (
            <div key={id}>
              <label className="flex cursor-pointer items-center gap-3 font-medium">
                <input
                  type="radio"
                  name="caution"
                  className={dot}
                  aria-describedby={`about-${id}`}
                  checked={preferences?.caution === id}
                  disabled={preferences === null || busy}
                  onChange={() => {
                    change(() => setCaution(id));
                  }}
                />
                {name}
              </label>
              <p id={`about-${id}`} className={`mt-0.5 pl-7 text-xs ${muted}`}>
                {description}
              </p>
            </div>
          ))}
        </div>
        <OutcomeText outcome={outcome} />
      </Section>
      <Section
        title="Always ask before"
        about={
          preferences?.caution === "dangerous"
            ? "Signing in, restarting and changing the system also ask, and have no switch"
            : "These switches count if Sky-Dev asks before sensitive steps"
        }
      >
        {QUESTIONS.map(({ id, name, about }) => (
          <Switch
            key={name}
            label={name}
            about={about}
            checked={isAsked(id, preferences)}
            disabled={preferences?.caution !== "essentials" || busy || id === null}
            onChange={(isOn) => {
              if (preferences && id !== null)
                change(() => setAsks({ ...preferences.asks, [id]: isOn }));
            }}
          />
        ))}
      </Section>
    </>
  );
}

interface PartProps {
  choices: Choices | null;
  save: Save;
}

function Speed({ choices, save }: PartProps) {
  const { outcome, run } = useAction();
  const chosen = PACES.find(({ id }) => id === choices?.pace);
  return (
    <Row
      title="Pace"
      about={chosen?.description ?? "How quickly it clicks and types"}
      aboutId="about-pace"
      below={<OutcomeText outcome={outcome} />}
    >
      <Segmented
        label="Pace"
        describedBy="about-pace"
        name="pace"
        options={PACES}
        value={choices?.pace}
        disabled={choices === null}
        onChange={(pace) =>
          void run(async () => {
            await save({ pace });
            return null;
          })
        }
      />
    </Row>
  );
}

function Limits({ choices, save }: PartProps) {
  const { outcome, run } = useAction();
  const keep = (change: Partial<Choices>) =>
    run(async () => {
      await save(change);
      return "Saved.";
    });
  return (
    <div role="group" aria-label="A task ends after" aria-describedby="about-limits">
      <Row
        title="A task ends after"
        about="Whichever comes first. You can set 5 to 200 steps and 1 to 120 minutes. A guide has its own limits, because you set the pace there."
        aboutId="about-limits"
        below={<OutcomeText outcome={outcome} />}
      >
        <NumberField
          after="steps"
          value={choices?.mostSteps}
          least={5}
          most={200}
          onSave={(mostSteps) => keep({ mostSteps })}
        />
        or
        <NumberField
          after="minutes"
          value={choices?.mostMinutes}
          least={1}
          most={120}
          onSave={(mostMinutes) => keep({ mostMinutes })}
        />
      </Row>
    </div>
  );
}
