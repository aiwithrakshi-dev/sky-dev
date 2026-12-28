import { listen } from "@tauri-apps/api/event";
import { Check, Mic } from "lucide-react";
import { useEffect, useId, useState } from "react";

import {
  forgetMyVoice,
  getMicrophones,
  hearLevel,
  leftOutToday,
  setOnlyMe,
  teachVoice,
  type Language,
  type LeftOut,
} from "./ipc";
import { Chip, Page, Row, Section, Segmented, Switch } from "./kit";
import { LANGUAGES } from "./language";
import { bad, button, field, ghostButton, muted, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";
import { useChoices, type Save } from "./useChoices";
import { OptionBox, useVoiceStatus, type CardProps } from "./VoiceOption";

interface PageProps {
  /** Opens the page where it is chosen who turns speech into text. */
  onModels: () => void;
}

/** How Sky-Dev hears: the language, whose voice, and through which microphone. */
export function VoicePage({ onModels }: PageProps) {
  const { status, outcome, load } = useVoiceStatus();
  return (
    <Page
      title="Voice"
      about="Talk to Sky-Dev as you would to a person. It listens while it is open, while it works, and while you hold the talk keys."
    >
      <OutcomeText outcome={outcome} />
      <LanguageCard status={status} load={load} onModels={onModels} />
      <YourVoiceCard status={status} load={load} />
      <LeftOutCard />
      <MicrophoneCard status={status} load={load} />
    </Page>
  );
}

function LanguageCard({ status, load, onModels }: CardProps & PageProps) {
  const about = useId();
  const { choices, outcome: loaded, save } = useChoices();
  const { outcome, run } = useAction();
  const { by, problem } = status?.hearing ?? { by: null, problem: null };

  return (
    <Section label="Language">
      <Row
        title="Language"
        about="Sky-Dev listens, answers and speaks only in this language, whatever you say or type."
        aboutId={about}
        below={<OutcomeText outcome={loaded ?? outcome} />}
      >
        <Segmented
          label="Language"
          describedBy={about}
          name="language"
          options={LANGUAGES.map(({ id, code, own, name }) => ({
            ...{ id, name: own, lang: code },
            ...(own === name ? {} : { also: name }),
          }))}
          value={choices?.language}
          disabled={choices === null}
          onChange={(language) =>
            void run(async () => {
              await save({ language });
              // Not everyone who turns speech into text knows every language.
              return load();
            })
          }
        />
      </Row>
      <Row
        title="Who turns it into text"
        about={
          <span role="status" className={problem === null ? undefined : bad}>
            {problem ?? (by !== null && `What you say is turned into text by ${by}.`)}
          </span>
        }
      >
        <button type="button" className={quietButton} onClick={onModels}>
          {problem === null ? "Change it" : "Open Providers & models"}
        </button>
      </Row>
    </Section>
  );
}

/** What to read, so that Sky-Dev learns how somebody sounds. As many as in owner.rs. */
const SENTENCES: Record<Language, readonly string[]> = {
  english: [
    "This is my voice, and I would like you to listen to me and to nobody else.",
    "Please open my mail, read the last message, and tell me what it says.",
    "On Sunday morning we walked to the market and bought fresh fruit and flowers.",
  ],
  hindi: [
    "यह मेरी आवाज़ है, और मैं चाहता हूँ कि आप सिर्फ़ मेरी बात सुनें।",
    "मेरा मेल खोलिए, आख़िरी संदेश पढ़िए, और बताइए कि उसमें क्या लिखा है।",
    "रविवार की सुबह हम बाज़ार गए और ताज़े फल और फूल ख़रीदे।",
  ],
  kannada: [
    "ಇದು ನನ್ನ ಧ್ವನಿ, ನೀವು ನನ್ನ ಮಾತನ್ನು ಮಾತ್ರ ಕೇಳಬೇಕು ಎಂದು ನನ್ನ ಆಸೆ.",
    "ನನ್ನ ಮೇಲ್ ತೆರೆಯಿರಿ, ಕೊನೆಯ ಸಂದೇಶವನ್ನು ಓದಿ, ಅದರಲ್ಲಿ ಏನಿದೆ ಎಂದು ಹೇಳಿ.",
    "ಭಾನುವಾರ ಬೆಳಿಗ್ಗೆ ನಾವು ಮಾರುಕಟ್ಟೆಗೆ ಹೋಗಿ ತಾಜಾ ಹಣ್ಣು ಮತ್ತು ಹೂವುಗಳನ್ನು ತಂದೆವು.",
  ],
};

/** So that a television or somebody else in the room is not taken for the user. */
function YourVoiceCard({ status, load }: CardProps) {
  const { choices } = useChoices();
  /** Which sentence is next. `null` while nobody teaches it. */
  const [next, setNext] = useState<number | null>(null);
  const forgetting = useAction();
  const other = useAction();
  const [said, setSaid] = useState<string | null>(null);
  const knowsMe = status?.knowsMe ?? false;

  return (
    <Section label="Your voice">
      <Row
        title="Your voice"
        about={
          knowsMe
            ? "Sky-Dev knows how you sound. What a television or somebody else in the room says is not sent anywhere."
            : "Does Sky-Dev take a television or other people for you? Teach it your voice: read three sentences aloud, in a quiet room. That stays on this computer."
        }
      >
        {next === null && (
          <>
            {knowsMe && (
              <Chip hue="emerald" icon={Check}>
                Known
              </Chip>
            )}
            <button
              type="button"
              className={knowsMe ? quietButton : button}
              disabled={status === null}
              onClick={() => {
                forgetting.clear();
                setSaid(null);
                setNext(0);
              }}
            >
              {knowsMe ? "Teach it again" : "Teach it my voice"}
            </button>
            {knowsMe && (
              <button
                type="button"
                className={ghostButton}
                disabled={forgetting.busy}
                onClick={() =>
                  void forgetting.run(async () => {
                    setSaid(null);
                    await forgetMyVoice();
                    await load();
                    return "Your voice is forgotten. Sky-Dev listens to everybody again.";
                  })
                }
              >
                Forget my voice
              </button>
            )}
          </>
        )}
      </Row>
      {next !== null && (
        <Teaching
          language={choices?.language ?? "english"}
          sentence={next}
          onNext={setNext}
          onDone={async () => {
            await load();
            setNext(null);
            setSaid("Sky-Dev knows your voice now, and listens only to you.");
          }}
          onCancel={() => {
            setNext(null);
          }}
        />
      )}
      {knowsMe && next === null && (
        <Switch
          label="Listen only to me"
          about="If you have a cold and it does not know you, turn this off, or hold the talk keys"
          checked={status?.onlyMe ?? false}
          disabled={other.busy}
          onChange={(onlyMe) =>
            void other.run(async () => {
              await setOnlyMe(onlyMe);
              return load();
            })
          }
        />
      )}
      <OutcomeText
        outcome={
          said === null ? (forgetting.outcome ?? other.outcome) : { worked: true, message: said }
        }
      />
    </Section>
  );
}

const REASONS: readonly (readonly [keyof LeftOut, string])[] = [
  ["somebodyElse", "Another voice, or the rest of the room"],
  ["itsOwnVoice", "Its own voice"],
  ["noSpeech", "Noise without clear speech"],
  ["onlyThanks", "Only a thank you"],
  ["tooLate", "Something newer was waiting"],
];
const LOOK_AGAIN_MS = 5000;

/** Shows that it does not act on everything that it hears. */
function LeftOutCard() {
  const [counts, setCounts] = useState<LeftOut | null>(null);
  useEffect(() => {
    let isOpen = true;
    const look = () =>
      void leftOutToday().then(
        (counts) => {
          if (isOpen) setCounts(counts);
        },
        // The numbers are only for information.
        () => undefined,
      );
    look();
    const timer = setInterval(look, LOOK_AGAIN_MS);
    return () => {
      isOpen = false;
      clearInterval(timer);
    };
  }, []);
  if (counts === null) return null;
  const all = REASONS.reduce((sum, [reason]) => sum + counts[reason], 0);
  return (
    <Section label="Left out today">
      <Row
        title="Sentences it did not act on"
        about="Only the numbers are kept, and not what was said."
      >
        <span className="tabular-nums">{all}</span>
      </Row>
      {REASONS.filter(([reason]) => counts[reason] > 0).map(([reason, name]) => (
        <Row key={reason} title={name}>
          <span className="tabular-nums">{counts[reason]}</span>
        </Row>
      ))}
    </Section>
  );
}

interface TeachingProps {
  language: Language;
  /** Which one is next, from 0 on. */
  sentence: number;
  onNext: (sentence: number) => void;
  onDone: () => Promise<void>;
  /** Without it there is no such button. */
  onCancel?: () => void;
}

/** One sentence after the other, which the user reads aloud. */
export function Teaching({ language, sentence, onNext, onDone, onCancel }: TeachingProps) {
  const { busy, outcome, run } = useAction();
  const sentences = SENTENCES[language];
  const read = () =>
    void run(async () => {
      if (await teachVoice(sentence)) await onDone();
      else onNext(sentence + 1);
      return null;
    });
  return (
    <div className="flex flex-col items-center gap-4 py-6 text-center">
      <div aria-hidden="true" className="flex gap-1.5">
        {sentences.map((text, index) => (
          <span
            key={text}
            className={`h-[3px] w-10 rounded-full ${index < sentence ? "bg-primary" : index === sentence ? "rainbow-line" : "bg-active"}`}
          />
        ))}
      </div>
      <p className={`text-xs ${muted}`}>
        Sentence {sentence + 1} of {sentences.length}. Press the button, then read this aloud:
      </p>
      <p
        role="status"
        lang={LANGUAGES.find(({ id }) => id === language)?.code}
        className="max-w-xl text-xl/8 font-medium"
      >
        {sentences[sentence]}
      </p>
      {busy && <Level bars={28} />}
      <div className="flex flex-wrap items-center justify-center gap-2">
        {onCancel && (
          <button type="button" className={ghostButton} disabled={busy} onClick={onCancel}>
            Cancel
          </button>
        )}
        <button type="button" className={button} disabled={busy} onClick={read}>
          <Mic aria-hidden="true" className="size-4" />
          {busy ? "Listening… read now" : "Read it"}
        </button>
      </div>
      <OutcomeText outcome={outcome} />
    </div>
  );
}

function MicrophoneCard({ status, load }: CardProps) {
  const { choices, outcome, save } = useChoices();
  return (
    <Section label="Microphone">
      <Device chosen={choices?.microphone ?? null} disabled={choices === null} save={save} />
      <Loudness />
      <OptionBox
        option="whileWorking"
        status={status}
        load={load}
        label="Keep listening while Sky-Dev works"
        about="So that you can say “stop”, “pause” and “continue” during a task"
      />
      <OutcomeText outcome={outcome} />
    </Section>
  );
}

interface DeviceProps {
  chosen: string | null;
  disabled: boolean;
  save: Save;
}

function Device({ chosen, disabled, save }: DeviceProps) {
  const id = useId();
  const [names, setNames] = useState<string[]>([]);
  const { outcome, run } = useAction();
  useEffect(() => {
    const look = () =>
      void run(async () => {
        setNames(await getMicrophones());
        return null;
      });
    look();
    // A headset may have been plugged in.
    window.addEventListener("focus", look);
    return () => {
      window.removeEventListener("focus", look);
    };
  }, [run]);
  // The one that is saved may be unplugged now.
  const all = chosen === null || names.includes(chosen) ? names : [chosen, ...names];

  return (
    <Row
      title={<label htmlFor={id}>Input device</label>}
      about={
        chosen !== null && !names.includes(chosen)
          ? "It is not plugged in now, so Sky-Dev uses the one of your system"
          : "Used whenever Sky-Dev listens"
      }
      below={<OutcomeText outcome={outcome} />}
    >
      <select
        id={id}
        className={`${field} w-60`}
        disabled={disabled}
        value={chosen ?? ""}
        onChange={(event) => {
          const microphone = event.target.value === "" ? null : event.target.value;
          void run(async () => {
            await save({ microphone });
            return null;
          });
        }}
      >
        <option value="">System default</option>
        {all.map((name) => (
          <option key={name} value={name}>
            {name}
          </option>
        ))}
      </select>
    </Row>
  );
}

function Loudness() {
  const { busy, outcome, run } = useAction();
  return (
    <Row
      title="Input level"
      about="Listens for five seconds. Nothing is recorded or sent."
      below={<OutcomeText outcome={outcome} />}
    >
      {busy && <Level bars={16} />}
      <button
        type="button"
        className={quietButton}
        disabled={busy}
        onClick={() =>
          void run(async () => {
            await hearLevel();
            return null;
          })
        }
      >
        {busy ? "Speak now…" : "Test it"}
      </button>
    </Row>
  );
}

/** How loud it is right now, as the core tells it. */
function Level({ bars }: { bars: number }) {
  const [level, setLevel] = useState(0);
  useEffect(() => {
    const event = listen<number>("microphone-level", ({ payload }) => {
      setLevel(payload);
    });
    return () => {
      void event.then((stop) => {
        stop();
      });
    };
  }, []);
  return (
    <div
      role="meter"
      aria-label="How loud it is"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(level * 100)}
      className="flex h-5 items-center gap-[3px]"
    >
      {Array.from({ length: bars }, (_, index) => (
        <span
          key={index}
          className={`h-3.5 w-1 rounded-full ${index < level * bars ? "bg-pink-solid" : "bg-active"}`}
        />
      ))}
    </div>
  );
}
