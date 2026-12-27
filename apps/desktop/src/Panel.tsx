import { listen } from "@tauri-apps/api/event";
import { KeyRound } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import { Allow } from "./Allow";
import { captionsOf, hasSteps, readingTime, useCaptions } from "./useCaptions";
import { Captions } from "./Captions";
import { StepAloud } from "./GuideStep";
import {
  agree,
  clearMarks,
  closeAgent,
  fitPanel,
  getPanelStatus,
  leaveLine,
  openSettings,
  pauseTask,
  startTask,
  tellTask,
  type PanelStatus,
  type Task,
  type Voice,
} from "./ipc";
import { Tile } from "./kit";
import { codeOf } from "./language";
import { Listening } from "./Listening";
import { isDeaf } from "./pose";
import { Progress } from "./Progress";
import { QuestionCard } from "./QuestionCard";
import { SystemPermissions } from "./SystemPermissions";
import { isHeld, isRunning, wordsOf } from "./task";
import { asksInWords, TypeLine } from "./TypeLine";
import { AgentName, Planner, Sheet, stateOf } from "./Sheet";
import { button, muted } from "./ui";
import { UpdateNotice } from "./UpdateNotice";
import { OutcomeText, useAction } from "./useAction";
import { useSigns } from "./useSigns";

/** How often it looks whether the user has done something in the settings. */
const LOOK_EVERY_MS = 2000;
/** The microphone needs a moment to open. */
const TIME_TO_HEAR_MS = 700;

/** Whether the keyboard is in this window. */
function useKeyboard() {
  const [here, setHere] = useState(() => document.hasFocus());
  useEffect(() => {
    const came = () => {
      setHere(true);
    };
    const went = () => {
      setHere(false);
    };
    window.addEventListener("focus", came);
    window.addEventListener("blur", went);
    return () => {
      window.removeEventListener("focus", came);
      window.removeEventListener("blur", went);
    };
  }, []);
  return here;
}

/** Whether something is so, and has been for a while. */
function useLasting(isSo: boolean, ms: number) {
  const [has, setHas] = useState(false);
  if (has && !isSo) setHas(false);
  useEffect(() => {
    if (!isSo) return;
    const timer = setTimeout(() => {
      setHas(true);
    }, ms);
    return () => {
      clearTimeout(timer);
    };
  }, [isSo, ms]);
  return has && isSo;
}

/**
 * The window is as high as what it shows, and away while there is nothing. A
 * window that is away paints nothing, and on a Mac its page is not even laid out
 * until somebody asks. So it is measured after every change of the page, and not
 * only when the page is told that its size has changed.
 */
function measure(page: HTMLDivElement) {
  let last: number | null = null;
  const tell = () => {
    // What only screen readers get is one pixel high. The rest of the page is
    // room for the shadow.
    const isEmpty = [...page.children].every((card) => (card as HTMLElement).offsetHeight <= 1);
    const height = isEmpty ? 0 : page.offsetHeight;
    if (height === last) return;
    last = height;
    void fitPanel(height);
  };
  const changes = new MutationObserver(tell);
  changes.observe(page, { attributes: true, characterData: true, childList: true, subtree: true });
  const sizes = new ResizeObserver(tell);
  sizes.observe(page);
  tell();
  return () => {
    changes.disconnect();
    sizes.disconnect();
  };
}

/** The card near the agent: captions, questions, steps and a line to type in. */
export function Panel() {
  const [setup, setSetup] = useState<PanelStatus | null>(null);
  const [task, setTask] = useState<Task | null>(null);
  const [voice, setVoice] = useState<Voice | null>(null);
  const { busy, outcome, run } = useAction();

  const load = useCallback(async () => {
    const status = await getPanelStatus();
    setSetup(status);
    // An event may have brought a newer one in the meantime.
    setTask((newer) => newer ?? status.task);
    setVoice((newer) => newer ?? status.voice);
  }, []);
  const look = useCallback(
    () =>
      run(async () => {
        await load();
        return null;
      }),
    [run, load],
  );

  useEffect(() => {
    const events = [
      listen<Task>("task", ({ payload }) => {
        setTask(payload);
      }),
      listen<Voice>("voice", ({ payload }) => {
        setVoice(payload);
      }),
    ];
    // The user may come back from the settings.
    const back = () => void look();
    back();
    window.addEventListener("focus", back);
    return () => {
      window.removeEventListener("focus", back);
      for (const event of events) {
        void event.then((stop) => {
          stop();
        });
      }
    };
  }, [look]);

  if (!setup || !task || !voice) return <main />;
  return (
    <Cards
      setup={setup}
      task={task}
      voice={voice}
      busy={busy}
      outcome={outcome}
      run={run}
      load={load}
      look={look}
    />
  );
}

interface Props extends Pick<ReturnType<typeof useAction>, "busy" | "outcome" | "run"> {
  setup: PanelStatus;
  task: Task;
  voice: Voice;
  /** Asks the core for everything again. */
  load: () => Promise<void>;
  /** The same, and says so if it does not answer. */
  look: () => Promise<boolean>;
}

function Cards({ setup, task, voice, busy, outcome, run, load, look }: Props) {
  /** Typed before Sky-Dev was allowed to do anything. */
  const [pending, setPending] = useState<string | null>(null);
  /** The user has put the finished task away. */
  const [putAway, setPutAway] = useState(false);
  /** The pointer is on it. */
  const [isRead, setIsRead] = useState(false);
  /** The user has chosen the update in the menu of the icon. */
  const [updateAsked, setUpdateAsked] = useState(false);
  /** What was said about listening that the user has put away. */
  const [silenced, setSilenced] = useState<string | null>(null);
  const [text, setText] = useState("");
  /** How often the user has asked for the line to type in. */
  const [asked, setAsked] = useState(0);
  const [isAsked, setIsAsked] = useState(false);
  /** Why the line was there when the user has put it away. */
  const [notFor, setNotFor] = useState<string | null>(null);
  const [before, setBefore] = useState({ awake: false, running: false });
  /** They were typing when the task began. */
  const [cutsIn, setCutsIn] = useState(false);
  const hasKeyboard = useKeyboard();
  const page = useRef<HTMLElement>(null);

  const { awake, problem } = voice;
  const running = isRunning(task);
  if (before.awake !== awake || before.running !== running) {
    setBefore({ awake, running });
    const begins = running && !before.running;
    const hasText = text.trim() !== "";
    // The line makes room for a task, and closing the agent closes it as well. Whoever is
    // typing keeps it, or the rest would go to the app.
    if ((begins && !hasText) || (before.awake && !awake)) setIsAsked(false);
    setCutsIn(begins && hasText && hasKeyboard && task.mode === "control");
    if (begins) setPutAway(false);
    if (before.awake && !awake) {
      setSilenced(null);
      // What is finished has been seen. What is not stays.
      if (!running) setPutAway(true);
    }
  }
  // The first click of the task would take the keyboard away from them, before their next
  // letter holds it. What is left of a line that they have put away does not matter.
  useEffect(() => {
    if (cutsIn && document.activeElement instanceof HTMLTextAreaElement) void pauseTask();
  }, [cutsIn]);
  // Each try begins without a problem, also one that fails a moment later. So it is over
  // only when it hears them.
  const hears = voice.state !== "off" && voice.state !== "starting";
  if (hears && problem === null && silenced !== null) setSilenced(null);

  const isSetUp = setup.missing === null && setup.allowed;
  const isOpen = awake || isAsked;
  useSigns(awake);

  // The settings may have changed since it was open last.
  useEffect(() => {
    if (awake) void look();
  }, [awake, look]);
  // What is missing is set up in another window, so nothing tells this one.
  const waits = isOpen && !isSetUp;
  useEffect(() => {
    if (!waits) return;
    const timer = setInterval(() => {
      // The next look comes in a moment.
      load().catch(() => undefined);
    }, LOOK_EVERY_MS);
    return () => {
      clearInterval(timer);
    };
  }, [waits, load]);

  useEffect(() => {
    const events = [
      listen("type", () => {
        setIsAsked(true);
        setNotFor(null);
        setAsked((asked) => asked + 1);
      }),
      listen("update-asked", () => {
        void run(async () => {
          await load();
          setUpdateAsked(true);
          return null;
        });
      }),
    ];
    return () => {
      for (const event of events) {
        void event.then((stop) => {
          stop();
        });
      }
    };
  }, [run, load]);

  const cannotHear = useLasting(isDeaf(voice, task), TIME_TO_HEAR_MS);
  let reason: string | null = null;
  if (asksInWords(task) && task.question?.theirs === null) {
    reason = `question ${task.question.id.toString()}`;
  } else if (isSetUp && !running && awake && (cannotHear || problem !== null)) reason = "deaf";
  if (reason === null && notFor !== null) setNotFor(null);
  const isWanted = isAsked && setup.missing === null;
  const hasLine = isWanted || (reason !== null && reason !== notFor);

  // The card may stay when the line goes, or when a question is answered. What is typed
  // next is for the app. If it only hears again, nobody was at the line.
  const types = isWanted || (hasLine && reason !== "deaf");
  const asks = task.question !== null;
  const last = useRef({ types: false, asks: false });
  useEffect(() => {
    if (!types && (last.current.types || (last.current.asks && !asks))) void leaveLine();
    last.current = { types, asks };
  }, [types, asks]);

  // Out of the way, as a search bar goes. A task is never stopped by this.
  useEffect(() => {
    const leave = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.isComposing) return;
      setIsAsked(false);
      setNotFor(reason);
      if (!running) void closeAgent();
    };
    window.addEventListener("keydown", leave);
    return () => {
      window.removeEventListener("keydown", leave);
    };
  }, [reason, running]);

  const isThinking = voice.thinking || voice.state === "understanding";
  const { shown, touch } = useCaptions(
    captionsOf(task, voice, setup.language),
    awake,
    voice.speaking || isThinking || voice.locked || (setup.keepsCard && task.phase === "ended"),
  );

  const send = (text: string) =>
    run(async () => {
      if (running || task.question) {
        await tellTask(text);
        setIsAsked(false);
      } else if (!setup.allowed) setPending(text);
      else await startTask(text);
      return null;
    });
  const allow = () =>
    void run(async () => {
      await agree();
      await load();
      if (pending !== null) {
        setPending(null);
        await startTask(pending);
      }
      return null;
    });
  const tryAgain = () =>
    void run(async () => {
      await startTask(task.wish);
      return null;
    });

  // What came of it goes as soon as something else is done. Then its steps would look as if
  // they were still to come.
  const isListed = hasSteps(task) && (running || task.result !== null) && !putAway;
  // Nothing says that the pointer has left something that is gone.
  if (!isListed && isRead) setIsRead(false);
  // While it sleeps, nobody closes it to be rid of what a task has left. So that goes by
  // itself, as the captions do. In a preview, the steps are what it is about.
  const isKept = setup.keepsCard || voice.speaking || voice.locked || isRead || hasKeyboard;
  const isLeft = isListed && !isOpen && !running && !isKept;
  const letters = [task.result?.text, ...(task.mode === "preview" ? task.steps.map(wordsOf) : [])];
  const time = readingTime(letters.join("").length);
  useEffect(() => {
    if (!isLeft) return;
    const timer = setTimeout(() => {
      setPutAway(true);
    }, time);
    return () => {
      clearTimeout(timer);
    };
  }, [isLeft, time]);

  const trouble = awake && problem && problem.text !== silenced ? problem : null;
  // An update can wait until there is no other card, so that it pushes none away.
  const canOffer =
    awake &&
    isSetUp &&
    !running &&
    !isListed &&
    shown.length === 0 &&
    [task.question, trouble, outcome].every((card) => card === null);
  // Until it is put off or gone.
  if (updateAsked && setup.update === null) setUpdateAsked(false);

  const state = stateOf(task, voice);
  return (
    // The card stands on the agent, so the newest is at the bottom. With very
    // large text, a small display may be too low for all of it. Then it scrolls,
    // from there on up. A scroll bar would flicker whenever the window grows,
    // which is a moment after the page. So only whoever is asked for the permission
    // gets one, because they have to know that there is more. It lies in the room for
    // the shadow, and the card stays as wide as it is.
    <main
      ref={page}
      tabIndex={-1}
      className={`flex h-screen flex-col-reverse overflow-x-hidden overflow-y-auto text-sm outline-none ${setup.allowed ? "[scrollbar-width:none]" : "[scrollbar-color:var(--firm)_transparent] [scrollbar-width:thin]"}`}
    >
      <h1 className="sr-only">{setup.name}</h1>
      <AgentName value={setup.name}>
        <Planner value={setup.planner}>
          <div
            ref={measure}
            className="mr-[calc(100%-100vw)] flex shrink-0 flex-col px-3 pt-1 pb-3"
          >
            {isOpen && setup.missing !== null && !running && (
              <Sheet state={{ hue: "violet", label: "Set up" }} aria-labelledby="set-up">
                <div className="flex gap-3.5">
                  <Tile hue="violet" icon={KeyRound} />
                  <div className="min-w-0 flex-1">
                    <h2 id="set-up" className="text-base font-medium">
                      Set up Sky-Dev first
                    </h2>
                    <p className={`mt-0.5 ${muted}`}>{setup.missing}</p>
                  </div>
                </div>
                <button
                  type="button"
                  className={`${button} mt-3 ml-auto flex`}
                  onClick={() => void openSettings("Providers & models")}
                >
                  Open Settings
                </button>
              </Sheet>
            )}
            {isOpen && setup.missing === null && !setup.allowed && !running && (
              <Allow
                receivers={setup.receivers}
                speech={setup.speech}
                speechHere={setup.speechHere}
                voiceBy={setup.voiceBy}
                caution={setup.caution}
                pending={pending}
                busy={busy}
                onAllow={allow}
              />
            )}
            <div className="peer">
              {isOpen && setup.allowed && !running && <SystemPermissions />}
            </div>
            {isListed && (
              <Progress
                task={task}
                state={state}
                voice={voice}
                folded={running && task.mode === "guide" && !hasKeyboard && task.warning === null}
                onTouch={setIsRead}
                onPutAway={() => {
                  setPutAway(true);
                  // What the answer was about goes with it.
                  if (task.marks) void clearMarks();
                }}
                onTryAgain={tryAgain}
              />
            )}
            {task.mode === "guide" && <StepAloud task={task} />}
            {task.question && (
              <QuestionCard
                key={task.question.id}
                question={task.question}
                held={isHeld(task)}
                hasLine={hasLine}
              />
            )}
            <Captions
              captions={shown}
              task={task}
              state={state}
              isWorking={task.phase === "working" && task.question === null}
              showsBird={setup.showsBird}
              lang={codeOf(setup.language)}
              onTouch={touch}
              onTryAgain={tryAgain}
              onNewTask={() => {
                setIsAsked(true);
                setNotFor(null);
                setAsked((asked) => asked + 1);
              }}
            />
            {/* Without the first permission, the card for that one asks for both. */}
            {trouble && (setup.allowed || trouble.help !== "agree") && (
              <Listening
                problem={trouble}
                speech={setup.speech}
                speechHere={setup.speechHere}
                onPutAway={() => {
                  setSilenced(trouble.text);
                }}
              />
            )}
            {outcome && (isOpen || running || hasLine) && (
              <Sheet state={{ hue: "red", label: "Did not work" }} aria-label="What went wrong">
                <OutcomeText outcome={outcome} />
              </Sheet>
            )}
            {/* Only its own card knows whether a Mac still has to allow something. */}
            <div className={updateAsked ? undefined : "peer-not-empty:hidden"}>
              <UpdateNotice
                version={canOffer || updateAsked ? setup.update : null}
                onPress={() => {
                  (page.current?.querySelector("textarea") ?? page.current)?.focus();
                }}
                onChange={load}
              />
            </div>
            {hasLine && (
              <TypeLine
                task={task}
                text={text}
                onText={setText}
                onUse={(isTyping) => {
                  // It hears again in a moment, and must not take the line out of their hands.
                  if (isTyping || reason === "deaf") setIsAsked(true);
                }}
                busy={busy}
                asked={isAsked ? asked : 0}
                onSend={send}
              />
            )}
          </div>
        </Planner>
      </AgentName>
    </main>
  );
}
