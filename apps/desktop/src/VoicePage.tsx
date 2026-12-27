import { useCallback, useEffect, useId, useState } from "react";

import {
  forgetMyVoice,
  forgetVoice,
  getVoiceStatus,
  listVoices,
  saveName,
  saveVoice,
  setEar,
  setOnlyMe,
  setVoiceOptions,
  teachVoice,
  tryName,
  type Ear,
  type Language,
  type VoiceInfo,
  type VoiceOptions,
  type VoiceStatus,
} from "./ipc";
import { Key } from "./Key";
import { LANGUAGES } from "./language";
import { TalkShortcut } from "./TalkShortcut";
import { bad, button, card, field, muted, quietButton, tick } from "./ui";
import { OutcomeText, useAction } from "./useAction";
import { useChoices } from "./useChoices";

interface PageProps {
  /** Opens the page where it is chosen who turns speech into text. */
  onModels: () => void;
}

/** Everything about talking: the language, the name, the voice, and when it listens. */
export function VoicePage({ onModels }: PageProps) {
  const [status, setStatus] = useState<VoiceStatus | null>(null);
  const { outcome, run } = useAction();

  const load = useCallback(async () => {
    setStatus(await getVoiceStatus());
    return null;
  }, []);
  useEffect(() => {
    const look = () => void run(load);
    look();
    // What it needs may have been set up elsewhere.
    window.addEventListener("focus", look);
    return () => {
      window.removeEventListener("focus", look);
    };
  }, [run, load]);

  return (
    <>
      <h1 className="text-xl font-semibold">Voice</h1>
      <p className={`mt-2 text-sm ${muted}`}>
        Talk to Sky-Dev as you would to a person. It hears you, answers aloud and does what you say.
      </p>
      <OutcomeText outcome={outcome} />
      <div className="mt-6 space-y-6 text-sm">
        <LanguageCard status={status} load={load} onModels={onModels} />
        <YourVoiceCard status={status} load={load} />
        <NameCard status={status} load={load} />
        <VoiceCard status={status} load={load} />
        <TalkingCard status={status} load={load} />
      </div>
    </>
  );
}

interface CardProps {
  status: VoiceStatus | null;
  load: () => Promise<null>;
}

function LanguageCard({ status, load, onModels }: CardProps & PageProps) {
  const heading = useId();
  const about = useId();
  const { choices, outcome: loaded, save } = useChoices();
  const { outcome, run } = useAction();
  const { by, problem } = status?.hearing ?? { by: null, problem: null };

  return (
    <section aria-labelledby={heading} className={card}>
      <h2 id={heading} className="font-medium">
        Language
      </h2>
      <p id={about} className={`mt-1 ${muted}`}>
        Sky-Dev listens, answers and speaks only in this language, whatever you say or type.
      </p>
      <div
        role="radiogroup"
        aria-labelledby={heading}
        aria-describedby={about}
        className="mt-3 space-y-2.5"
      >
        {LANGUAGES.map(({ id, code, own, name }) => (
          <label key={id} className="flex items-center gap-3">
            <input
              type="radio"
              name="language"
              className={tick}
              checked={choices?.language === id}
              disabled={choices === null}
              onChange={() =>
                void run(async () => {
                  await save({ language: id });
                  // Not everyone who turns speech into text knows every language.
                  return load();
                })
              }
            />
            <span>
              <span lang={code}>{own}</span> {own !== name && <span className={muted}>{name}</span>}
            </span>
          </label>
        ))}
      </div>
      <OutcomeText outcome={loaded ?? outcome} />
      <div className="mt-4 border-t border-neutral-200 pt-4 dark:border-neutral-700">
        <p role="status" className={problem === null ? muted : bad}>
          {problem ?? (by !== null && `What you say is turned into text by ${by}.`)}
        </p>
        <button type="button" className={`${quietButton} mt-3`} onClick={onModels}>
          {problem === null ? "Change that under Models" : "Open Models"}
        </button>
      </div>
    </section>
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
  const heading = useId();
  const about = useId();
  const { choices } = useChoices();
  /** Which sentence is next. `null` while nobody teaches it. */
  const [next, setNext] = useState<number | null>(null);
  const teaching = useAction();
  const other = useAction();
  const language = choices?.language ?? "english";
  const sentences = SENTENCES[language];
  const knowsMe = status?.knowsMe ?? false;

  const read = (sentence: number) =>
    void teaching.run(async () => {
      const isDone = await teachVoice(sentence);
      if (!isDone) {
        setNext(sentence + 1);
        return null;
      }
      setNext(null);
      await load();
      return "Sky-Dev knows your voice now, and listens only to you.";
    });

  return (
    <section aria-labelledby={heading} className={card}>
      <h2 id={heading} className="font-medium">
        Your voice
      </h2>
      <p id={about} className={`mt-1 ${muted}`}>
        {knowsMe
          ? "Sky-Dev knows how you sound. What a television or somebody else in the room says is not sent anywhere."
          : "Does Sky-Dev take a television or other people for you? Teach it your voice: read three sentences aloud, in a quiet room. That stays on this computer."}
      </p>
      {knowsMe && next === null && (
        <label className="mt-3 flex items-center gap-3">
          <input
            type="checkbox"
            className={tick}
            checked={status?.onlyMe ?? false}
            disabled={other.busy}
            onChange={(event) => {
              const onlyMe = event.target.checked;
              void other.run(async () => {
                await setOnlyMe(onlyMe);
                return load();
              });
            }}
          />
          Listen only to me
        </label>
      )}
      {next !== null && (
        <div className="mt-3">
          <p className={muted}>
            Sentence {next + 1} of {sentences.length}. Press the button, then read this aloud:
          </p>
          <p
            role="status"
            lang={LANGUAGES.find(({ id }) => id === language)?.code}
            className="mt-2 text-base font-medium"
          >
            {sentences[next]}
          </p>
        </div>
      )}
      <div className="mt-3 flex flex-wrap items-center gap-3">
        {next === null ? (
          <button
            type="button"
            className={knowsMe ? quietButton : button}
            disabled={status === null}
            onClick={() => {
              teaching.clear();
              setNext(0);
            }}
          >
            {knowsMe ? "Teach it again" : "Teach it my voice"}
          </button>
        ) : (
          <>
            <button
              type="button"
              className={button}
              disabled={teaching.busy}
              onClick={() => {
                read(next);
              }}
            >
              {teaching.busy ? "Listening… read now" : "Read it"}
            </button>
            <button
              type="button"
              className={quietButton}
              disabled={teaching.busy}
              onClick={() => {
                teaching.clear();
                setNext(null);
              }}
            >
              Cancel
            </button>
          </>
        )}
        {knowsMe && next === null && (
          <button
            type="button"
            className={quietButton}
            disabled={other.busy}
            onClick={() =>
              void other.run(async () => {
                teaching.clear();
                await forgetMyVoice();
                await load();
                return "Your voice is forgotten. Sky-Dev listens to everybody again.";
              })
            }
          >
            Forget my voice
          </button>
        )}
      </div>
      <OutcomeText outcome={teaching.outcome ?? other.outcome} />
    </section>
  );
}

const EARS: { ear: Ear; name: string }[] = [
  { ear: "keen", name: "Easily, also when I say it in my own way" },
  { ear: "normal", name: "Normally" },
  { ear: "strict", name: "Only when I say it clearly" },
];

/** What to do with the name, or how to choose one. */
function aboutName(status: VoiceStatus | null) {
  if (!status?.name) {
    return "Choose a name that you do not say otherwise. With “Hey” before it, it is heard much more surely.";
  }
  const { name, shortName, call, hearsName } = status;
  const closes = `Say “Bye ${shortName}” to close it.`;
  // While the switch below is off, nobody listens for the name.
  if (!hearsName) return closes;
  const opens = `Say “${call}” to open it, in any app. ${closes}`;
  return call === name ? opens : `${opens} “${name}” by itself works too, but not as surely.`;
}

function NameCard({ status, load }: CardProps) {
  const heading = useId();
  const about = useId();
  const aboutEar = useId();
  const saving = useAction();
  const hearing = useAction();
  const trying = useAction();
  /** `null` until they change something. */
  const [typed, setTyped] = useState<string | null>(null);
  const saved = status?.name ?? "";
  const text = typed ?? saved;
  const isChanged = typed !== null && typed.trim() !== saved;

  return (
    <section aria-labelledby={heading} className={card}>
      <h2 id={heading} className="font-medium">
        Its name
      </h2>
      <form
        className="mt-2 flex flex-wrap items-end gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          trying.clear();
          void saving.run(async () => {
            const message = await saveName(text.trim());
            await load();
            // They may have gone on typing.
            setTyped((newer) => (newer === text ? null : newer));
            return message;
          });
        }}
      >
        <label className="min-w-0 flex-1">
          What you call it
          <input
            className={`${field} mt-1 block w-full`}
            placeholder="Hey Jarvis"
            aria-describedby={about}
            spellCheck={false}
            autoComplete="off"
            maxLength={60}
            disabled={status === null}
            value={text}
            onChange={(event) => {
              setTyped(event.target.value);
            }}
          />
        </label>
        <button
          type="submit"
          className={button}
          aria-label="Save the name"
          disabled={!isChanged || text.trim() === "" || saving.busy}
        >
          Save
        </button>
      </form>
      <p id={about} className={`mt-2 ${muted}`}>
        {aboutName(status)}
      </p>
      <OutcomeText outcome={isChanged && saving.outcome?.worked ? null : saving.outcome} />

      <OptionBox
        option="hearsName"
        status={status}
        load={load}
        disabled={saved === ""}
        label="Open when I say its name"
        about="It then listens for its name all the time. That happens on this computer only: until it has heard its name, no sound is kept or sent anywhere."
      />
      {status?.hearsName && status.nameProblem !== null && (
        <p role="alert" className={`mt-2 pl-7 ${bad}`}>
          {status.nameProblem}
        </p>
      )}
      <label className="mt-3 block pl-7">
        How it hears its name
        <select
          className={`${field} mt-1 block w-full`}
          aria-describedby={aboutEar}
          disabled={saved === "" || !status?.hearsName}
          value={status?.ear ?? "normal"}
          onChange={(event) => {
            const ear = event.target.value as Ear;
            void hearing.run(async () => {
              await setEar(ear);
              return load();
            });
          }}
        >
          {EARS.map(({ ear, name }) => (
            <option key={ear} value={ear}>
              {name}
            </option>
          ))}
        </select>
      </label>
      <p id={aboutEar} className={`mt-1 pl-7 ${muted}`}>
        If it does not hear you, choose “Easily”. It may then open more often when nobody has called
        it.
      </p>
      <OutcomeText outcome={hearing.outcome} />
      <div className="mt-3 flex flex-wrap items-center gap-3 pl-7">
        <button
          type="button"
          className={quietButton}
          aria-label={trying.busy ? undefined : "Try the name"}
          disabled={saved === "" || isChanged || trying.busy}
          onClick={() => void trying.run(tryName)}
        >
          {trying.busy ? "Listening…" : "Try it"}
        </button>
        <p role="status" className="font-medium">
          {status && trying.busy && `Say “${status.call}” now.`}
        </p>
      </div>
      <div className="pl-7">
        <OutcomeText outcome={trying.outcome} />
      </div>
    </section>
  );
}

function VoiceCard({ status, load }: CardProps) {
  const heading = useId();
  const about = useId();
  const { busy, outcome, run } = useAction();
  const looking = useAction();
  /** `null` until they change something. */
  const [typed, setTyped] = useState<string | null>(null);
  const [voices, setVoices] = useState<VoiceInfo[] | null>(null);
  const hasKey = status?.hasKey ?? false;
  const voice = status?.voice ?? null;
  const id = typed ?? voice?.id ?? "";
  const chosen = voices?.find((voice) => voice.id === id.trim());
  // Without a key there is nothing to choose from any more.
  if (!hasKey && voices !== null) setVoices(null);

  return (
    <section aria-labelledby={heading} className={card}>
      <h2 id={heading} className="font-medium">
        Its voice
      </h2>
      <p className={`mt-1 ${muted}`}>
        {voice
          ? `Sky-Dev speaks with ${voice.name || "your voice"} from ElevenLabs.`
          : "Sky-Dev speaks with the voice of your computer. With a key of ElevenLabs it gets a voice that sounds like a person, and that knows all three languages."}
      </p>
      <div className="mt-4 border-t border-neutral-200 pt-4 dark:border-neutral-700">
        <Key provider={{ id: "elevenLabs", name: "ElevenLabs", hasKey }} refresh={load} />
      </div>
      <form
        className="mt-4"
        onSubmit={(event) => {
          event.preventDefault();
          void run(async () => {
            const message = await saveVoice(id.trim());
            await load();
            setTyped((newer) => (newer === id ? null : newer));
            return message;
          });
        }}
      >
        <div className="flex flex-wrap items-end gap-2">
          <label className="min-w-0 flex-1">
            Voice ID
            <input
              className={`${field} mt-1 block w-full`}
              aria-describedby={about}
              spellCheck={false}
              autoComplete="off"
              disabled={!hasKey}
              value={id}
              onChange={(event) => {
                setTyped(event.target.value);
              }}
            />
          </label>
          <button
            type="button"
            className={quietButton}
            disabled={!hasKey || looking.busy}
            onClick={() =>
              void looking.run(async () => {
                const found = await listVoices();
                setVoices(found);
                return found.length === 0
                  ? "There are no voices in your account yet. Add one at elevenlabs.io, then press the button again."
                  : null;
              })
            }
          >
            {looking.busy ? "Looking…" : "Choose from my voices"}
          </button>
        </div>
        {voices !== null && voices.length > 0 && (
          <label className="mt-3 block">
            My voices
            <select
              className={`${field} mt-1 block w-full`}
              value={chosen?.id ?? ""}
              onChange={(event) => {
                setTyped(event.target.value);
              }}
            >
              <option value="" disabled>
                Choose a voice
              </option>
              {voices.map(({ id, name, about }) => (
                <option key={id} value={id}>
                  {about ? `${name} – ${about}` : name}
                </option>
              ))}
            </select>
          </label>
        )}
        <OutcomeText outcome={looking.outcome} />
        <p id={about} className={`mt-2 ${muted}`}>
          {hasKey
            ? "Copy the ID of a voice at elevenlabs.io, or choose one of yours. A voice from its Voice Library needs a paid plan."
            : "First paste your key above."}
        </p>
        <div className="mt-3 flex flex-wrap gap-2">
          <button type="submit" className={button} disabled={!hasKey || id.trim() === "" || busy}>
            {busy ? "Testing…" : "Save and test"}
          </button>
          {voice && (
            <button
              type="button"
              className={quietButton}
              disabled={busy}
              onClick={() =>
                void run(async () => {
                  await forgetVoice();
                  await load();
                  setTyped(null);
                  return "Sky-Dev speaks with the voice of your computer again.";
                })
              }
            >
              Use my computer’s voice
            </button>
          )}
        </div>
      </form>
      <OutcomeText outcome={outcome} />
      <p className={`mt-4 border-t border-neutral-200 pt-4 dark:border-neutral-700 ${muted}`}>
        ElevenLabs gets the text of everything that Sky-Dev says aloud with its voice. If it also
        turns what you say into text, it gets the sound of that. Unless you have agreed on something
        else with it, it keeps both in the USA, and may use them to improve its models until you
        turn that off in your account there. It bills you directly.
      </p>
    </section>
  );
}

function TalkingCard({ status, load }: CardProps) {
  const heading = useId();
  return (
    <section aria-labelledby={heading} className={card}>
      <h2 id={heading} className="font-medium">
        Talking
      </h2>
      <OptionBox
        option="speaks"
        status={status}
        load={load}
        label="Say answers aloud"
        about="People near you can hear them. You always see them as text as well."
      />
      <OptionBox
        option="talksOver"
        status={status}
        load={load}
        label="Let me talk over it"
        about="Sky-Dev stops speaking and listens as soon as you talk. If it interrupts itself, turn this off. “Stop” and its name still work then."
      />
      <OptionBox
        option="whileWorking"
        status={status}
        load={load}
        label="Keep listening while Sky-Dev works"
        about="So that you can say “stop”, “pause” and “continue” during a task."
      />
      <OptionBox
        option="showsAsleep"
        status={status}
        load={load}
        label="Show it in the corner while it sleeps"
        about={`Otherwise you open it ${status?.hearsName ? "by its name, " : ""}with the talk shortcut or with its icon next to the clock.`}
      />
      <TalkShortcut status={status} load={load} />
    </section>
  );
}

interface OptionProps extends CardProps {
  option: keyof VoiceOptions;
  disabled?: boolean;
  label: string;
  about: string;
}

/** One switch. All of them are saved together. */
function OptionBox({ option, status, load, disabled = false, label, about }: OptionProps) {
  const id = useId();
  const { busy, outcome, run } = useAction();
  const choose = (isOn: boolean) =>
    void run(async () => {
      // Another switch may have been used a moment ago.
      const { hearsName, whileWorking, speaks, talksOver, showsAsleep } = await getVoiceStatus();
      try {
        await setVoiceOptions({
          ...{ hearsName, whileWorking, speaks, talksOver, showsAsleep },
          [option]: isOn,
        });
      } finally {
        await load();
      }
      return null;
    });
  return (
    <div className="mt-3">
      <label className="flex items-start gap-3">
        <input
          type="checkbox"
          className={`mt-0.5 ${tick}`}
          aria-describedby={id}
          checked={status?.[option] ?? false}
          disabled={status === null || disabled || busy}
          onChange={(event) => {
            choose(event.target.checked);
          }}
        />
        {label}
      </label>
      <p id={id} className={`pl-7 ${muted}`}>
        {about}
      </p>
      <OutcomeText outcome={outcome} />
    </div>
  );
}
