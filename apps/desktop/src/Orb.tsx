import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState, type MouseEvent } from "react";

import { clickOrb, getOrbStatus, openOrbMenu, type OrbStatus, type Task, type Voice } from "./ipc";
import { OrbPainter } from "./OrbPainter";
import { isStruck, poseOf, sentenceOf } from "./pose";
import { isRunning } from "./task";

/** How long it shows that a task is done. */
const DONE_MS = 1800;
/** The disc, as motion.ts has it: 28 around (36, 36), and 60 around (84, 84). */
const SMALL = "top-2 left-2 size-14";
const BIG = "top-6 left-6 size-30";

/**
 * The agent itself: one round button that shows what Sky-Dev does. The window is
 * as large as the disc and a little more, and the picture stays where it is when
 * the window changes its size.
 */
export function Orb() {
  const [status, setStatus] = useState<OrbStatus | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const painter = useRef<OrbPainter | null>(null);

  useEffect(() => {
    if (!canvas.current) return;
    const orb = new OrbPainter(canvas.current);
    painter.current = orb;
    let current = true;
    /** What came before the answer of the core, which may be older. */
    let newer: Partial<OrbStatus> = {};
    const change = (part: Partial<OrbStatus>) => {
      newer = { ...newer, ...part };
      setStatus((status) => status && { ...status, ...part });
    };
    const load = async () => {
      const status = await getOrbStatus();
      if (!current) return;
      if (newer.big === undefined) orb.resize(status.big, 0);
      setStatus({ ...status, ...newer });
    };
    const events = [
      listen<Voice>("voice", ({ payload }) => {
        change({ voice: payload });
      }),
      listen<Task>("task", ({ payload }) => {
        change({ task: payload });
      }),
      listen<{ big: boolean; ms: number }>("orb-size", ({ payload: { big, ms } }) => {
        orb.resize(big, ms);
        change({ big });
        // It may wake with a name that was saved in the meantime.
        if (big) {
          void getOrbStatus().then(
            ({ name }) => {
              if (current) change({ name });
            },
            () => undefined,
          );
        }
      }),
      listen<boolean>("orb-seen", ({ payload }) => {
        orb.seen(payload);
      }),
      listen<number>("voice-level", ({ payload }) => {
        orb.hear(payload);
      }),
      listen<number>("speech-level", ({ payload }) => {
        orb.say(payload);
      }),
    ];
    // Without an answer the next event does not help either. Then there is no
    // agent to see, and the icon next to the clock still works.
    void Promise.all(events)
      .then(load)
      .catch(() => undefined);
    return () => {
      current = false;
      orb.end();
      for (const event of events) {
        void event.then((stop) => {
          stop();
        });
      }
    };
  }, []);

  // Nobody has to read anything to see that it has worked.
  const hasWorked = status?.task.phase === "ended" && status.task.result?.worked === true;
  const [wasWorking, setWasWorking] = useState(false);
  const [isDone, setIsDone] = useState(false);
  const isAtWork = status !== null && isRunning(status.task);
  if (isAtWork !== wasWorking) {
    setWasWorking(isAtWork);
    setIsDone(!isAtWork && hasWorked);
  }
  useEffect(() => {
    if (!isDone) return;
    const timer = setTimeout(() => {
      setIsDone(false);
    }, DONE_MS);
    return () => {
      clearTimeout(timer);
    };
  }, [isDone]);

  const usual = status && poseOf(status.voice, status.task);
  const pose = isDone && (usual === "sleeps" || usual === "listens") ? "done" : usual;
  const struck = status !== null && pose !== null && isStruck(pose, status.voice);
  const question = status?.task.question?.id.toString() ?? "";
  useEffect(() => {
    if (pose) painter.current?.show(pose, struck, question);
  }, [pose, struck, question]);

  const { state, click } =
    status && pose ? sentenceOf(pose, status.name, status.task) : { state: "", click: "" };
  return (
    <main className="fixed inset-0 overflow-hidden select-none">
      <canvas
        ref={canvas}
        aria-hidden="true"
        className="absolute top-0 left-0 size-42 max-w-none"
      />
      {status && (
        <button
          type="button"
          aria-label={`${state} ${click}`}
          title={`${state} ${click}`}
          className={`absolute cursor-pointer rounded-full outline-offset-3 outline-focus focus-visible:outline-3 ${status.big ? BIG : SMALL}`}
          onClick={(event) => {
            // Many people open everything with two clicks. The second one would
            // close it again.
            if (event.detail < 2) void clickOrb();
          }}
          onContextMenu={(event: MouseEvent) => {
            event.preventDefault();
            void openOrbMenu();
          }}
        />
      )}
      {/* Always there, so that screen readers say the changes. */}
      <p role="status" className="sr-only">
        {state}
      </p>
    </main>
  );
}
