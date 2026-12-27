import { Check, Mic } from "lucide-react";
import { useId, useState } from "react";

import {
  forgetVoice,
  listVoices,
  saveName,
  saveVoice,
  setEar,
  tryName,
  type Ear,
  type SpeechSpeed,
  type VoiceInfo,
  type VoiceStatus,
} from "./ipc";
import { Key } from "./Key";
import { Page, Row, Section, Segmented, type Option } from "./kit";
import { bad, button, field, muted, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";
import { useChoices } from "./useChoices";
import { OptionBox, useVoiceStatus, type CardProps } from "./VoiceOption";

/** What the user calls it, and how it sounds when it answers. */
export function NamePage() {
  const { status, outcome, load } = useVoiceStatus();
  return (
    <Page title="Name & voice" about="What you call it, and how it sounds when it answers.">
      <OutcomeText outcome={outcome} />
      <NameCard status={status} load={load} />
      <VoiceCard status={status} load={load} />
      <TalkingCard status={status} load={load} />
    </Page>
  );
}

const EARS: Option<Ear>[] = [
  { id: "keen", name: "Easily" },
  { id: "normal", name: "Normally" },
  { id: "strict", name: "Strictly" },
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

/** What it is called, and how it hears that. */
export function NameCard({ status, load }: CardProps) {
  const id = useId();
  const saving = useAction();
  const hearing = useAction();
  const trying = useAction();
  /** `null` until they change something. */
  const [typed, setTyped] = useState<string | null>(null);
  const saved = status?.name ?? "";
  const text = typed ?? saved;
  const isChanged = typed !== null && typed.trim() !== saved;

  return (
    <Section label="Its name">
      <form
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
        <Row
          title={<label htmlFor={`${id}-name`}>What you call it</label>}
          about={aboutName(status)}
          aboutId={`${id}-about`}
          below={
            <OutcomeText outcome={isChanged && saving.outcome?.worked ? null : saving.outcome} />
          }
        >
          <input
            id={`${id}-name`}
            className={`${field} w-52`}
            placeholder="Hey Jarvis"
            aria-describedby={`${id}-about`}
            spellCheck={false}
            autoComplete="off"
            maxLength={60}
            disabled={status === null}
            value={text}
            onChange={(event) => {
              setTyped(event.target.value);
            }}
          />
          <button
            type="submit"
            className={button}
            aria-label="Save the name"
            disabled={!isChanged || text.trim() === "" || saving.busy}
          >
            Save
          </button>
        </Row>
      </form>
      <div>
        <OptionBox
          option="hearsName"
          status={status}
          load={load}
          disabled={saved === ""}
          label="Open when I say its name"
          about="It then listens for its name all the time. That happens on this computer only: until it has heard its name, no sound is kept or sent anywhere."
        />
        {status?.hearsName && status.nameProblem !== null && (
          <p role="alert" className={`mt-2 ${bad}`}>
            {status.nameProblem}
          </p>
        )}
      </div>
      <Row
        title="How it hears its name"
        about="If it does not hear you, choose “Easily”. It may then open more often when nobody has called it."
        aboutId={`${id}-ear`}
        below={
          <>
            <p role="status" className="font-medium not-empty:mt-2">
              {status && trying.busy && `Say “${status.call}” now.`}
            </p>
            <OutcomeText outcome={hearing.outcome} />
            <OutcomeText outcome={trying.outcome} />
          </>
        }
      >
        <Segmented
          label="How it hears its name"
          describedBy={`${id}-ear`}
          name="ear"
          options={EARS}
          value={status?.ear ?? "normal"}
          disabled={saved === "" || !status?.hearsName}
          onChange={(ear) =>
            void hearing.run(async () => {
              await setEar(ear);
              return load();
            })
          }
        />
        <button
          type="button"
          className={quietButton}
          aria-label={trying.busy ? undefined : "Try the name"}
          disabled={saved === "" || isChanged || trying.busy}
          onClick={() => void trying.run(tryName)}
        >
          <Mic aria-hidden="true" className="size-4" />
          {trying.busy ? "Listening…" : "Try it"}
        </button>
      </Row>
    </Section>
  );
}

function VoiceCard({ status, load }: CardProps) {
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
    <Section label="Its voice">
      <div>
        <Key
          provider={{ id: "elevenLabs", name: "ElevenLabs", hasKey, tested: null }}
          about={
            voice
              ? `Sky-Dev speaks with ${voice.name || "your voice"} from ElevenLabs.`
              : "Sky-Dev speaks with the voice of your computer. With a key of ElevenLabs it gets a voice that sounds like a person, and that knows all three languages."
          }
          refresh={load}
        />
      </div>
      <form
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
        <Row
          title={<label htmlFor={`${about}-id`}>Voice ID</label>}
          about={
            hasKey
              ? "Copy the ID of a voice at elevenlabs.io, or choose one of yours. A voice from its Voice Library needs a paid plan."
              : "First paste your key above."
          }
          aboutId={about}
          below={<OutcomeText outcome={looking.outcome} />}
        >
          <input
            id={`${about}-id`}
            className={`${field} w-60 font-mono text-[13px]`}
            aria-describedby={about}
            spellCheck={false}
            autoComplete="off"
            disabled={!hasKey}
            value={id}
            onChange={(event) => {
              setTyped(event.target.value);
            }}
          />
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
        </Row>
        {voices !== null && voices.length > 0 && (
          <label className="mt-3 block text-xs font-medium">
            My voices
            <select
              className={`${field} mt-1 block w-full font-normal`}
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
        <div className="mt-3 flex flex-wrap items-center gap-2">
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
        <div role="status">
          {outcome && (
            <p
              className={`mt-3 flex items-center gap-2.5 rounded-[10px] border px-3 py-2.5 text-xs font-medium ${outcome.worked ? "border-emerald-line bg-emerald-bg text-emerald-ink" : "border-red-line bg-red-bg text-red-ink"}`}
            >
              {outcome.worked && <Check aria-hidden="true" className="size-4 shrink-0" />}
              {outcome.message}
            </p>
          )}
        </div>
      </form>
      <p className={`text-xs ${muted}`}>
        ElevenLabs gets the text of everything that Sky-Dev says aloud with its voice. If it also
        turns what you say into text, it gets the sound of that. Unless you have agreed on something
        else with it, it keeps both in the USA, and may use them to improve its models until you
        turn that off in your account there. It bills you directly.
      </p>
    </Section>
  );
}

const SPEEDS: Option<SpeechSpeed>[] = [
  { id: "slow", name: "Slow" },
  { id: "normal", name: "Normal" },
  { id: "fast", name: "Fast" },
];

function TalkingCard({ status, load }: CardProps) {
  const { choices, save } = useChoices();
  const { outcome, run } = useAction();
  return (
    <Section label="Talking">
      <OptionBox
        option="speaks"
        status={status}
        load={load}
        label="Say answers aloud"
        about="People near you can hear them. You always see them as text as well."
      />
      <Row
        title="How fast it speaks"
        about="Counts from the next sentence on"
        below={<OutcomeText outcome={outcome} />}
      >
        <Segmented
          label="How fast it speaks"
          name="speed"
          options={SPEEDS}
          value={choices?.speechSpeed}
          disabled={choices === null}
          onChange={(speechSpeed) =>
            void run(async () => {
              await save({ speechSpeed });
              return null;
            })
          }
        />
      </Row>
      <OptionBox
        option="talksOver"
        status={status}
        load={load}
        label="Let me talk over it"
        about="Sky-Dev stops speaking and listens as soon as you talk. If it interrupts itself, turn this off. “Stop” and its name still work then."
      />
      <OptionBox
        option="showsAsleep"
        status={status}
        load={load}
        label="Show it in the corner while it sleeps"
        about={`Otherwise you open it ${status?.hearsName ? "by its name, " : ""}with the talk shortcut or with its icon next to the clock.`}
      />
    </Section>
  );
}
