import { Layers, KeyRound, Mic, Monitor, type LucideIcon } from "lucide-react";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";

import { drawOrb, SIZE } from "./drawOrb";
import { agree, getModelsStatus, setRole, type Language, type ModelsStatus } from "./ipc";
import { Key } from "./Key";
import { Kingfisher } from "./Kingfisher";
import { Key as Cap, Segmented, Tile, type Hue } from "./kit";
import { LANGUAGES } from "./language";
import { Motion } from "./motion";
import { NameCard } from "./NamePage";
import { Permissions } from "./Permissions";
import { RolePicker } from "./RolePicker";
import { button, card, ghostButton, heroButton, link, muted, quietButton } from "./ui";
import { OutcomeText, useAction } from "./useAction";
import { useChoices } from "./useChoices";
import { useVoiceStatus } from "./VoiceOption";
import { Teaching } from "./VoicePage";

const large = "h-11 px-5";
const STEPS = 7;

interface StepProps {
  onNext: () => void;
}

/** The first steps, one after the other. Everything in them is in the settings as well. */
export function Welcome({ onDone }: { onDone: () => void }) {
  const [step, setStep] = useState(0);
  const page = useRef<HTMLElement>(null);
  const go = (to: number) => () => {
    setStep(to);
  };
  // The button that was pressed is gone, and the new page begins at its title.
  useEffect(() => {
    if (step > 0) page.current?.querySelector("h1")?.focus();
    if (page.current) page.current.scrollTop = 0;
  }, [step]);

  const next = go(step + 1);
  const pages = [
    <Hello key="hello" onNext={next} />,
    <Sees key="sees" onNext={next} />,
    <System key="system" onNext={next} />,
    <Connect key="connect" onNext={next} />,
    <Name key="name" onNext={next} />,
    <Voice key="voice" onNext={next} />,
    <Try key="try" onNext={onDone} />,
  ];
  return (
    <main
      ref={page}
      className="relative flex h-full flex-col overflow-x-hidden overflow-y-auto text-sm"
    >
      <header className="flex h-12 shrink-0 items-center gap-3 px-4">
        <span className="w-28">
          {step > 0 && (
            <button type="button" className={ghostButton} onClick={go(step - 1)}>
              Back
            </button>
          )}
        </span>
        <span aria-hidden="true" className="flex flex-1 justify-center gap-1.5">
          {pages.map(({ key }, index) => (
            <span
              key={key}
              className={`h-[3px] w-8 rounded-full ${index < step ? "bg-primary" : index === step ? "rainbow-line" : "bg-active"}`}
            />
          ))}
        </span>
        <span className="flex w-28 justify-end">
          <button type="button" className={ghostButton} onClick={onDone}>
            Skip setup
          </button>
        </span>
      </header>
      <p className="sr-only" role="status">
        Step {step + 1} of {STEPS}
      </p>
      <div className="mx-auto flex w-full max-w-[600px] flex-1 flex-col justify-center gap-4 px-5 py-4">
        {pages[step]}
      </div>
    </main>
  );
}

/** One soft light behind what matters. */
const Glow = ({ tone }: { tone: string }) => (
  <span
    aria-hidden="true"
    className={`pointer-events-none absolute -top-40 left-1/2 -z-10 h-72 w-[520px] -translate-x-1/2 rounded-full opacity-(--glow) blur-3xl ${tone}`}
  />
);

const Title = ({
  children,
  about,
  centred = false,
}: {
  children: ReactNode;
  about: ReactNode;
  centred?: boolean;
}) => (
  <div className={centred ? "text-center" : undefined}>
    <h1 tabIndex={-1} className="text-[30px]/[38px] font-semibold tracking-[-0.015em] outline-none">
      {children}
    </h1>
    <p className="mt-2 text-base text-soft">{about}</p>
  </div>
);

const Next = ({ children }: { children: ReactNode }) => (
  <div className="flex flex-wrap items-center justify-end gap-2 pt-1">{children}</div>
);

const Hello = ({ onNext }: StepProps) => (
  <div className="flex flex-col items-center gap-6">
    <Glow tone="bg-orange-solid" />
    <Kingfisher className="w-56" />
    <Title
      centred
      about="Sky-Dev sees your screen, plans with the AI model you choose, and works your apps while you watch."
    >
      Say it. Sky-Dev <span className="rainbow-word">does it.</span>
    </Title>
    <button type="button" className={heroButton} onClick={onNext}>
      Get started
    </button>
    <p className={`text-xs ${muted}`}>It works with your own API key.</p>
  </div>
);

const SEEN: { hue: Hue; icon: LucideIcon; title: string; about: string }[] = [
  {
    hue: "sky",
    icon: Monitor,
    title: "Your screen, only during a task",
    about:
      "Pictures of all your displays, and what is in the window in front, go to the AI provider you choose.",
  },
  {
    hue: "pink",
    icon: Mic,
    title: "Your voice, while it is open or works",
    about:
      "For its name it listens on this computer only. That sound is not kept or sent. You choose who turns the rest into text: this computer, or a provider.",
  },
  {
    hue: "violet",
    icon: Layers,
    title: "What it learns stays here",
    about: "You see all of it under Memory, and can take any of it away.",
  },
  {
    hue: "indigo",
    icon: KeyRound,
    title: "Your keys stay in your computer’s password store",
    about: "Sky-Dev has no servers. Nothing is sent to us.",
  },
];

/** The consent. Nothing is captured before it. Keep it in step with docs/PRIVACY.md. */
function Sees({ onNext }: StepProps) {
  const [hasRead, setHasRead] = useState(false);
  const { busy, outcome, run } = useAction();
  return (
    <>
      <Title about="Before anything is captured, here is exactly what leaves this computer.">
        What Sky-Dev sees
      </Title>
      <ul className="space-y-2">
        {SEEN.map(({ hue, icon, title, about }) => (
          <li key={title} className={`${card} flex items-center gap-3.5 py-2.5`}>
            <Tile hue={hue} icon={icon} />
            <span className="min-w-0 flex-1">
              <span className="block font-medium">{title}</span>
              <span className={`mt-0.5 block text-xs ${muted}`}>{about}</span>
            </span>
          </li>
        ))}
      </ul>
      <p className={`text-xs ${muted}`}>
        With your OK, Sky-Dev may also use your mouse and keyboard. It only asks before paying,
        signing in, shutting down or deleting something for good, and never types passwords. Moving
        your mouse pauses it, and Esc twice stops it. You allow this once, and can take it back
        under Modes & safety.
      </p>
      <label className="flex cursor-pointer items-center gap-3">
        <input
          type="checkbox"
          className="size-5 shrink-0 accent-(--primary)"
          checked={hasRead}
          onChange={(event) => {
            setHasRead(event.target.checked);
          }}
        />
        I understand what is captured and where it goes
      </label>
      <OutcomeText outcome={outcome} />
      <Next>
        <button type="button" className={`${quietButton} ${large}`} onClick={onNext}>
          Not now
        </button>
        <button
          type="button"
          className={`${button} ${large}`}
          disabled={!hasRead || busy}
          onClick={() =>
            void run(async () => {
              await agree();
              onNext();
              return null;
            })
          }
        >
          I agree
        </button>
      </Next>
    </>
  );
}

const System = ({ onNext }: StepProps) => (
  <>
    <Title about="Your computer asks for these itself. You can change them later in its settings.">
      What your computer has to allow
    </Title>
    <Permissions />
    <Next>
      <button type="button" className={`${button} ${large}`} onClick={onNext}>
        Continue
      </button>
    </Next>
  </>
);

function Connect({ onNext }: StepProps) {
  const [status, setStatus] = useState<ModelsStatus | null>(null);
  const { outcome, run } = useAction();
  const refresh = useCallback(async () => {
    const found = await getModelsStatus();
    const { planner, decider } = found.roles;
    // Both jobs have to be given to somebody. One model can do both, to begin with.
    if (planner && !decider) {
      await setRole("decider", planner.provider, planner.model);
      setStatus(await getModelsStatus());
    } else setStatus(found);
    return null;
  }, []);
  useEffect(() => {
    void run(refresh);
  }, [run, refresh]);

  const clouds = status?.providers.filter(({ id }) => id !== "elevenLabs" && id !== "compatible");
  const usable =
    status?.providers.filter(
      ({ id, hasKey }) =>
        id !== "elevenLabs" && (id === "compatible" ? status.serverAddress !== null : hasKey),
    ) ?? [];
  const isReady = status?.roles.planner !== undefined;
  return (
    <>
      <Title about="Bring your own key. You pay the provider directly, and can switch at any time.">
        Connect a model
      </Title>
      <OutcomeText outcome={outcome} />
      {clouds?.map((provider) => (
        <section key={provider.id} aria-label={provider.name} className={card}>
          <Key provider={provider} refresh={refresh} />
        </section>
      ))}
      {usable.length > 0 && (
        <RolePicker
          job="planner"
          title="Which model plans"
          description="It looks at the screen and plans each step, so it has to accept pictures and use tools. It also answers quick questions, until you give that job to a smaller model."
          choice={status?.roles.planner}
          providers={usable}
          refresh={refresh}
        />
      )}
      <p className={`text-xs ${muted}`}>
        For a model on this computer, such as with Ollama, use Providers & models in the settings.
        There you also choose who turns what you say into text.
      </p>
      <Next>
        <button
          type="button"
          className={`${isReady ? button : quietButton} ${large}`}
          onClick={onNext}
        >
          {isReady ? "Continue" : "Later"}
        </button>
      </Next>
    </>
  );
}

function Name({ onNext }: StepProps) {
  const { status, outcome, load } = useVoiceStatus();
  const { choices, save } = useChoices();
  const saving = useAction();
  const hasName = (status?.name ?? "") !== "";
  return (
    <>
      <Title about="Say the name in any app, and it opens.">Give it a name</Title>
      <Picture />
      <OutcomeText outcome={outcome} />
      <NameCard status={status} load={load} />
      <div className={`${card} flex flex-wrap items-center justify-between gap-3`}>
        <p className="font-medium">Language, for hearing and speaking</p>
        <Segmented<Language>
          label="Language"
          name="language"
          options={LANGUAGES.map(({ id, code, own, name }) => ({
            ...{ id, name: own, lang: code },
            ...(own === name ? {} : { also: name }),
          }))}
          value={choices?.language}
          disabled={choices === null}
          onChange={(language) =>
            void saving.run(async () => {
              await save({ language });
              return null;
            })
          }
        />
      </div>
      <OutcomeText outcome={saving.outcome} />
      <Next>
        <button
          type="button"
          className={`${hasName ? button : quietButton} ${large}`}
          onClick={onNext}
        >
          {hasName ? "Continue" : "Later"}
        </button>
      </Next>
    </>
  );
}

function Voice({ onNext }: StepProps) {
  const { choices } = useChoices();
  const { status, load } = useVoiceStatus();
  const [sentence, setSentence] = useState(0);
  const knowsMe = status?.knowsMe ?? false;
  return (
    <>
      <Glow tone="bg-pink-solid" />
      <Title centred about="Then a television or other people are not taken for you.">
        Let it know your voice
      </Title>
      <div className={card}>
        {knowsMe ? (
          <p role="status" className="py-6 text-center text-base">
            Sky-Dev knows your voice now, and listens only to you.
          </p>
        ) : (
          <Teaching
            language={choices?.language ?? "english"}
            sentence={sentence}
            onNext={setSentence}
            onDone={async () => {
              await load();
            }}
          />
        )}
      </div>
      <Next>
        <button
          type="button"
          className={`${knowsMe ? button : quietButton} ${large}`}
          onClick={onNext}
        >
          {knowsMe ? "Continue" : "Later"}
        </button>
      </Next>
    </>
  );
}

function Try({ onNext }: StepProps) {
  const { status } = useVoiceStatus();
  const call = status?.call ?? "";
  const keys = status?.shortcutName.split("+") ?? [];
  return (
    <div className="flex flex-col items-center gap-6">
      <Glow tone="bg-violet-solid" />
      <Picture />
      <Title centred about="Then say: “Open my Downloads folder.”">
        {call === "" ? (
          <>
            Hold the keys <span className="rainbow-word">and speak</span>
          </>
        ) : (
          <>
            Say <span className="rainbow-word">“{call}”</span>
          </>
        )}
      </Title>
      <p className={`flex flex-wrap items-center justify-center gap-1.5 text-xs ${muted}`}>
        {call === "" ? "The keys are" : "Or hold"}
        {keys.map((key) => (
          <Cap key={key}>{key}</Cap>
        ))}
        {call === "" ? "in any app." : "and speak."} Click the round agent to open it.
      </p>
      <button type="button" className={`${button} ${large}`} onClick={onNext}>
        Finish setup
      </button>
      <p className={`text-xs ${muted}`}>
        You can go through these steps again. They are in the settings, under{" "}
        <button type="button" className={link} onClick={onNext}>
          General
        </button>
        .
      </p>
    </div>
  );
}

/** The agent, as it looks while it listens. A picture is enough here. */
function Picture() {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const context = canvas.current?.getContext("2d");
    if (!canvas.current || !context) return;
    const motion = new Motion();
    motion.still = true;
    motion.show("listens", false, "", 0);
    motion.resize(true, 0, 0);
    const scale = window.devicePixelRatio;
    canvas.current.width = Math.round(SIZE * scale);
    canvas.current.height = canvas.current.width;
    const isDay = !window.matchMedia("(prefers-color-scheme: dark)").matches;
    drawOrb(context, motion.at(1), scale, isDay);
  }, []);
  return <canvas ref={canvas} aria-hidden="true" className="mx-auto size-42" />;
}
