import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useEffect, useLayoutEffect, useRef, useState } from "react";

import { DeedIcon } from "./icons";
import { Key, SOLID } from "./kit";
import { modeOf } from "./modes";
import {
  overlayPainted,
  type Drawing,
  type Mark,
  type Mode,
  type Note,
  type Point,
  type Rect,
} from "./ipc";
import {
  along,
  around,
  between,
  covers,
  distance,
  edgeTowards,
  grown,
  placeCaption,
  placeNotes,
  roomBeside,
} from "./placing";

const NOTHING: Drawing = {
  pointer: null,
  marks: [],
  caption: null,
  captionOnTop: false,
  beside: null,
  status: null,
  avoid: [],
};
/** Between a mark and what it is around. */
const ROOM = 5;
/** Between a note and what it is about. */
const GAP = 10;
/** An arrow needs some length to be seen. */
const ARROW = 72;
/** The widest note, except for words about no place in particular. */
const WIDEST = 320;
/** A note further away than this needs an arrow to what it is about. */
const NEAR = 32;
/** Under a field, apps show what else could be typed there. */
const SUGGESTIONS = 240;
/** The size of Sky-Dev's pointer. */
const POINTER = { width: 26, height: 30 };

/** What Sky-Dev draws on one display. Clicks go through all of it. */
export function Overlay() {
  const [drawing, setDrawing] = useState(NOTHING);
  const [places, setPlaces] = useState<ReadonlyMap<number, Rect>>(new Map());
  const [captionAt, setCaptionAt] = useState<Rect | null>(null);
  const cards = useRef(new Map<number, HTMLElement>());
  const captionCard = useRef<HTMLDivElement>(null);
  const { pointer, marks, caption, captionOnTop, beside, status, avoid } = drawing;
  const statusCard = useRef<HTMLDivElement>(null);
  const captionWidth = beside
    ? Math.min(WIDEST, roomBeside(beside, window.innerWidth, GAP))
    : "min(42rem, calc(100vw - 2rem))";

  useEffect(() => {
    // Only this display's drawing: `listen` from the event module hears all.
    const events = getCurrentWebviewWindow().listen<Drawing>("drawing", ({ payload }) => {
      setDrawing(payload);
    });
    void events.then(overlayPainted);
    return () => {
      void events.then((stop) => {
        stop();
      });
    };
  }, []);

  // How large a note is only shows once its text is there. This runs before
  // anything can be seen.
  useLayoutEffect(() => {
    const arrow = pointer && { ...pointer, ...POINTER };
    // The step has the first choice, and what was explained goes around it.
    const isStep = ({ note }: Mark) => note !== null && note.number !== null;
    const inOrder = [...marks].sort((a, b) => Number(isStep(b)) - Number(isStep(a)));
    const noted = inOrder.flatMap(({ id, shape, area }) => {
      const card = cards.current.get(id);
      if (!card) return [];
      const size = { width: card.offsetWidth, height: card.offsetHeight };
      const target = grown(area, ROOM);
      // The pointer belongs to what it points at.
      const about = arrow && covers(arrow, [target]) > 0 ? around(target, arrow) : target;
      return [{ id, about, size, gap: shape === "arrow" ? ARROW : GAP }];
    });
    const page = { width: window.innerWidth, height: window.innerHeight };
    const ways = marks.flatMap(({ area, from }) =>
      from ? along([from, edgeTowards(area, from)]) : [],
    );
    const suggestions = marks.flatMap(({ area: { x, y, width, height }, note }) =>
      note?.deed === "type" ? [{ x, y: y + height, width, height: SUGGESTIONS }] : [],
    );
    const seen = [...avoid, ...ways, ...suggestions, ...(arrow ? [arrow] : [])];
    // Nothing is written over what it is doing.
    const below = statusCard.current?.getBoundingClientRect();
    if (below) seen.push({ x: below.x, y: below.y, width: below.width, height: below.height });
    // Words about no place in particular have the most room to choose from, and
    // nothing of the step may be under them.
    const words = captionCard.current;
    if (caption && words) {
      const size = { width: words.offsetWidth, height: words.offsetHeight };
      const marked = marks.map(({ area }) => grown(area, 2 * ROOM));
      const others = [...marked, ...ways, ...suggestions, ...(arrow ? [arrow] : [])];
      const [place] = beside
        ? placeNotes([{ about: beside, size, gap: GAP }], page, avoid)
        : [placeCaption(size, page, captionOnTop, [...avoid, ...seen], others)];
      if (place) {
        setCaptionAt(place);
        seen.push(place);
      }
    }
    const found = placeNotes(noted, page, seen);
    setPlaces(new Map(found.map((place, index) => [noted[index]?.id ?? 0, place])));
  }, [marks, pointer, avoid, caption, captionOnTop, beside, status]);

  return (
    <main
      aria-label="Drawn by Sky-Dev"
      className="relative h-screen overflow-hidden text-sm text-ink antialiased"
    >
      {marks.map((mark) => (
        <Shape key={mark.id} mark={mark} note={places.get(mark.id)} />
      ))}
      {marks.map(({ id, note }) => {
        if (!note) return null;
        const place = places.get(id);
        return (
          <div
            key={id}
            ref={(card) => {
              if (card) cards.current.set(id, card);
              else cards.current.delete(id);
            }}
            className={`${sheet} absolute w-max max-w-80 rounded-xl px-3 py-2 ${place ? "" : "invisible"}`}
            style={{ left: place?.x ?? 0, top: place?.y ?? 0 }}
          >
            <Words note={note} />
          </div>
        );
      })}
      {pointer && (
        <svg
          {...POINTER}
          viewBox="0 0 26 30"
          aria-hidden="true"
          className="absolute drop-shadow-md duration-300 ease-out motion-safe:transition-[left,top]"
          style={{ left: pointer.x, top: pointer.y }}
        >
          <path
            d="M2 2 V23 L7.8 18 L12 27 L16.5 25 L12.3 16.3 H20.5 Z"
            className="fill-ink"
            stroke="url(#edge)"
            strokeWidth="2"
            strokeLinejoin="round"
          />
          <Rainbow id="edge" width={21} />
        </svg>
      )}
      {status && (
        <div
          ref={statusCard}
          className="absolute inset-x-0 mx-auto w-max"
          style={{ bottom: overTheTaskbar() }}
        >
          <Doing {...status} />
        </div>
      )}
      {caption && (
        <div
          ref={captionCard}
          className={`${sheet} absolute flex w-max gap-3 rounded-[20px] px-4 py-3 text-base ${captionAt ? "" : "invisible"}`}
          style={{ left: captionAt?.x ?? 0, top: captionAt?.y ?? 0, maxWidth: captionWidth }}
        >
          <span
            aria-hidden="true"
            className="rainbow-dot mt-[7px] size-2.5 shrink-0 rounded-full"
          />
          <div className="min-w-0">
            <Words note={caption} />
          </div>
        </div>
      )}
    </main>
  );
}

/** The overlay covers the taskbar as well, and nobody wants anything there. */
const overTheTaskbar = () => {
  const { height, availHeight } = window.screen;
  return Math.max(0, height - availHeight) + 14;
};

const DOING: Record<Mode, string> = {
  control: "Sky-Dev uses your mouse and keyboard",
  background: "Sky-Dev works in its window. Yours stay free.",
  preview: "Sky-Dev only shows what it would do",
  guide: "Sky-Dev points, you click",
};

/** How Sky-Dev works right now, and how to stop it. */
function Doing({ mode, paused }: { mode: Mode; paused: boolean }) {
  const { name = "", hue = "indigo" } = modeOf(mode) ?? {};
  return (
    <div
      className={`${sheet} flex h-10 items-center gap-2.5 rounded-full pr-3 pl-4 text-[13px] whitespace-nowrap`}
    >
      <span
        aria-hidden="true"
        className={`size-2 rounded-full ${paused ? SOLID.amber : SOLID[hue]}`}
      />
      <span className="font-medium">{paused ? "Paused" : name}</span>
      <span className="text-faint">
        {paused ? "Say “continue”, or click the agent" : DOING[mode]}
      </span>
      <span className="flex items-center gap-1 border-l border-line pl-2.5">
        <Key>Esc</Key>
        <Key>Esc</Key>
        <span className="ml-1 text-faint">stops</span>
      </span>
    </div>
  );
}

const sheet = "border border-edge bg-surface shadow-lg shadow-black/25";

/**
 * What the model says comes first, because it is in the user's language. What
 * to do exactly is always there as well: that is Sky-Dev's own, whatever the
 * model was made to say.
 */
function Words({ note: { number, deed, text, exact, caution } }: { note: Note }) {
  const words = text ?? exact;
  // Nobody can scroll here, and a whole letter would cover what it is for. The
  // card has everything.
  const lines = number === null ? "line-clamp-2" : "line-clamp-4";
  return (
    <div className="space-y-1 wrap-break-word">
      {words !== null && (
        <p
          className={`whitespace-pre-wrap ${text === null ? lines : "line-clamp-12"} ${exact === null ? "" : "font-medium"}`}
        >
          {number !== null && (
            <span className="mr-2 inline-grid min-w-5 place-items-center rounded-full border border-violet-line bg-violet-bg px-1.5 text-xs leading-5 text-violet-ink tabular-nums">
              {number}
            </span>
          )}
          {words}
        </p>
      )}
      {text !== null && exact !== null && (
        <p className="flex gap-1.5 text-xs text-faint">
          {deed && <DeedIcon deed={deed} />}
          <span className="line-clamp-4 min-w-0">{exact}</span>
        </p>
      )}
      {caution !== null && <p className="text-amber-ink">{caution}</p>}
    </div>
  );
}

/** `note` is where the words about it are. */
function Shape({ mark, note }: { mark: Mark; note: Rect | undefined }) {
  const { shape, area, from } = mark;
  const target = grown(area, ROOM);
  const isFar = note !== undefined && distance(note, target) > NEAR;
  let way: [Point, Point] | null = null;
  if (from) way = [from, edgeTowards(target, from)];
  else if (note && (shape === "arrow" || isFar)) way = between(note, target);
  else if (shape === "arrow") way = shortWay(target);
  return (
    <>
      {shape === "highlight" && (
        <div
          className="rainbow-frame absolute rounded-xl outline-2 outline-offset-1 outline-white/90 motion-safe:animate-notice"
          style={{ left: target.x, top: target.y, width: target.width, height: target.height }}
        />
      )}
      {(shape === "circle" || way) && (
        <svg aria-hidden="true" className="absolute inset-0 size-full fill-none">
          {shape === "circle" && <Line path={ellipse(target)} />}
          {way && <Arrow way={way} />}
          <Rainbow />
        </svg>
      )}
    </>
  );
}

/** For an arrow without words: from the lower right, where there is no text to cover. */
const shortWay = ({ x, y, width, height }: Rect): [Point, Point] => [
  { x: x + width + ARROW, y: y + height + ARROW * 0.7 },
  { x: x + width, y: y + height },
];

/** Around the middle of a rectangle. Its corners are empty, so they may be cut. */
function ellipse({ x, y, width, height }: Rect) {
  const [wide, high] = [width * 0.6, height * 0.6];
  const [left, middle] = [x + width / 2 - wide, y + height / 2];
  const half = `a ${wide.toFixed(1)} ${high.toFixed(1)} 0 1 1`;
  return `M ${left.toFixed(1)} ${middle.toFixed(1)} ${half} ${(2 * wide).toFixed(1)} 0 ${half} ${(-2 * wide).toFixed(1)} 0`;
}

/** The colours that everything has that Sky-Dev draws. */
const Rainbow = ({ id = "rainbow", width = 320 }) => (
  <defs>
    <linearGradient id={id} gradientUnits="userSpaceOnUse" x1="0" x2={width} spreadMethod="reflect">
      {["#f97316", "#ec4899", "#8b5cf6", "#6366f1", "#0ea5e9", "#10b981"].map((colour, index) => (
        <stop key={colour} offset={index / 5} stopColor={colour} />
      ))}
    </linearGradient>
  </defs>
);

/** On white, so that it shows on every background. */
function Line({ path }: { path: string }) {
  return (
    <>
      <path
        d={path}
        pathLength={1}
        className="stroke-white/80 motion-safe:animate-draw"
        strokeWidth="7"
        strokeLinecap="round"
      />
      <path
        d={path}
        pathLength={1}
        stroke="url(#rainbow)"
        className="motion-safe:animate-draw"
        strokeWidth="4"
        strokeLinecap="round"
      />
    </>
  );
}

function Arrow({ way: [start, end] }: { way: [Point, Point] }) {
  const [right, down] = [end.x - start.x, end.y - start.y];
  const length = Math.hypot(right, down);
  if (length < 1) return null;
  const point = (along: number, aside: number) => {
    const [x, y] = [right / length, down / length];
    return `${(start.x + x * along - y * aside).toFixed(1)} ${(start.y + y * along + x * aside).toFixed(1)}`;
  };
  // Bent a little, as people draw them.
  const line = `M ${point(0, 0)} Q ${point(length / 2, length / 8)} ${point(length, 0)}`;
  const head = `M ${point(length - 14, -9)} L ${point(length, 0)} L ${point(length - 14, 9)}`;
  return <Line path={`${line} ${head}`} />;
}
