import type { Pose } from "./pose";

// How the agent moves, as numbers only. drawOrb.ts makes a picture of them. All
// lengths are in radii of the disc, from its middle, and y grows downwards.

/** One moment of the agent. Any two can be mixed, so every pose can become any other. */
export interface Look {
  /** How bright the four lights are that turn inside. */
  lights: number;
  /** How much of the disc is one plain colour instead. */
  amber: number;
  red: number;
  green: number;
  /** The light around the disc: its colour, and how much of it there is. */
  glowRed: number;
  glowGreen: number;
  glowBlue: number;
  glow: number;
  /** How large the disc is, compared to its place. */
  scale: number;
  /** How far it is moved to the side. */
  shake: number;
  /** How much is seen of each sign. */
  bars: number;
  dots: number;
  arrow: number;
  hand: number;
  question: number;
  exclamation: number;
  pause: number;
  check: number;
  strike: number;
  /** The arc and the spark that go around it. */
  arc: number;
  spark: number;
  /** How far the bars follow a voice. */
  loud: number;
  /** How far the rings have gone out. */
  ring: number;
  /** How far everything inside is moved up. */
  nudge: number;
}

/** Where the disc is on the canvas, in the units of the page. */
export interface Place {
  middle: number;
  radius: number;
}

export interface Moment {
  look: Look;
  place: Place;
  /** How far the lights have turned, in radians. */
  angle: number;
  /** For what comes and goes in between, in milliseconds. */
  time: number;
  /** Pictures a second that this needs from now on. 0: it stands still. */
  rate: 0 | 30 | 60;
}

export const SMALL: Place = { middle: 36, radius: 28 };
export const BIG: Place = { middle: 84, radius: 60 };

const clamp = (value: number, least = 0, most = 1) => Math.min(most, Math.max(least, value));
const between = (from: number, to: number, part: number) => from + (to - from) * part;

/** A quiet room is about 0.2 and a voice about 0.7. */
export const loudness = (level: number) => clamp((level - 0.2) / 0.6);

const ATTACK_MS = 60;
const RELEASE_MS = 220;
/** Follows a loudness: quickly when it grows, and softly when it falls. */
export const followed = (value: number, wanted: number, ms: number) =>
  between(wanted, value, Math.exp(-ms / (wanted > value ? ATTACK_MS : RELEASE_MS)));

/** The curve that CSS calls cubic-bezier(x1, y1, x2, y2). */
export function bezier(x1: number, y1: number, x2: number, y2: number) {
  const at = (a: number, b: number, t: number) =>
    3 * (1 - t) * (1 - t) * t * a + 3 * (1 - t) * t * t * b + t * t * t;
  return (x: number) => {
    if (x <= 0) return 0;
    if (x >= 1) return 1;
    // x only grows with t, so halving finds it. 20 times is finer than a pixel.
    let [low, high] = [0, 1];
    for (let step = 0; step < 20; step++) {
      const t = (low + high) / 2;
      if (at(x1, x2, t) < x) low = t;
      else high = t;
    }
    return at(y1, y2, (low + high) / 2);
  };
}

/** The same as the core moves the window with. */
const travels = bezier(0.55, 0.55, 0, 1);
const settles = bezier(0.2, 0, 0, 1);

const TURN = 2 * Math.PI;
const VIOLET = [167, 139, 250] as const;
const PINK = [244, 114, 182] as const;
const INDIGO = [129, 140, 248] as const;
const SKY = [56, 189, 248] as const;
const ORANGE = [251, 146, 60] as const;
const AMBER = [251, 191, 36] as const;
const RED = [248, 113, 113] as const;
const GREEN = [52, 211, 153] as const;

const glows = (
  [glowRed, glowGreen, glowBlue]: readonly [number, number, number],
  glow: number,
) => ({
  ...{ glowRed, glowGreen, glowBlue, glow },
});
const REST: Look = {
  ...{ lights: 1, amber: 0, red: 0, green: 0 },
  ...glows(VIOLET, 0.35),
  ...{ scale: 1, shake: 0, loud: 0, ring: 0, nudge: 0 },
  ...{ bars: 0, dots: 0, arrow: 0, hand: 0, question: 0 },
  ...{ exclamation: 0, pause: 0, check: 0, strike: 0, arc: 0, spark: 0 },
};

const NUDGE_MS = 250;
/** The question mark is there first. */
const NUDGE_AFTER_MS = 170;
const SHAKE_MS = 600;
/** The tick jumps a little when it comes. */
const TICK_MS = 600;

/** What a pose looks like a while after it began. `still` is for reduced motion. */
function lookOf(pose: Pose, ms: number, loud: number, still: boolean): Look {
  switch (pose) {
    case "sleeps":
      return { ...REST, ...glows(VIOLET, 0.22) };
    case "deaf":
      return { ...REST, lights: 0.45, ...glows(VIOLET, 0.12) };
    case "listens":
      return {
        ...REST,
        ...glows(PINK, 0.35 + 0.35 * loud),
        ...{ bars: 1, loud, ring: loud },
      };
    case "thinks":
      return { ...REST, ...glows(INDIGO, 0.45), dots: 1, arc: 1 };
    case "speaks":
      return {
        ...REST,
        ...glows(ORANGE, 0.35 + 0.35 * loud),
        ...{ bars: 1, loud, scale: 1 + 0.05 * loud },
      };
    case "works":
      return { ...REST, ...glows(SKY, 0.45), arrow: 1, spark: 1 };
    case "asks": {
      const part = still ? 0 : clamp((ms - NUDGE_AFTER_MS) / NUDGE_MS);
      return {
        ...REST,
        ...glows(AMBER, 0.5),
        ...{ amber: 1, question: 1 },
        nudge: part < 1 ? 0.1 * Math.sin(Math.PI * part) : 0,
      };
    }
    case "yourTurn":
      return { ...REST, ...glows(VIOLET, 0.5), hand: 1 };
    case "paused":
      return { ...REST, ...glows(AMBER, 0.35), amber: 1, pause: 1 };
    case "wrong": {
      const part = still ? 1 : clamp(ms / SHAKE_MS);
      return {
        ...REST,
        ...glows(RED, 0.45),
        ...{ red: 1, exclamation: 1 },
        shake: part < 1 ? 0.06 * (1 - part) * Math.sin(3 * TURN * part) : 0,
      };
    }
    case "done": {
      const part = still ? 1 : clamp(ms / TICK_MS);
      return {
        ...REST,
        ...glows(GREEN, 0.5),
        ...{ green: 1, check: 1 },
        scale: part < 1 ? 1 + 0.06 * Math.sin(Math.PI * part) : 1,
      };
    }
  }
}

/** How long it takes the lights to go around once, in each pose. 0: they stand still. */
const ROUND_MS: Partial<Record<Pose, number>> = {
  listens: 8000,
  speaks: 4000,
  thinks: 2000,
  works: 4000,
};

function mixed(from: Look, to: Look, part: number): Look {
  if (part >= 1) return to;
  const look = { ...to };
  for (const key of Object.keys(to) as (keyof Look)[])
    look[key] = between(from[key], to[key], part);
  return look;
}

/** From one pose to another. Waking takes a little longer. */
const CHANGE_MS = 260;
const RISE_MS = 420;
/** The voice of the system does not say how loud it is. */
const SILENT_MS = 500;
/** Nobody sees a smaller difference. */
const LITTLE = 0.004;
/** With more time between two pictures it has stood still, and must not jump now. */
const LONGEST_STEP_MS = 40;

/**
 * The agent over time. It is asked for one moment after the other, and says how
 * soon it has to be asked again.
 */
export class Motion {
  /** No motion but the change of the picture itself. */
  still = false;
  private pose: Pose = "sleeps";
  private struck = false;
  private key = "";
  private began = 0;
  private changedAt = 0;
  private lasts = 0;
  private from: Look | null = null;
  private last: Look | null = null;
  private lastAt = 0;
  private angle = 0;
  private level = 0;
  private loud = 0;
  /** When the loudness of its own voice came last. */
  private toldAt = -Infinity;
  private place = SMALL;
  private wasPlace = SMALL;
  private movedAt = 0;
  private moveLasts = 0;

  /** `key` tells one question from the next. */
  show(pose: Pose, struck: boolean, key: string, now: number) {
    const isNew = this.pose !== pose || this.key !== key;
    if (!isNew && this.struck === struck) return;
    this.lasts = this.last === null || this.still ? 0 : CHANGE_MS;
    if (this.lasts > 0 && this.pose === "sleeps" && isNew) this.lasts = RISE_MS;
    this.from = this.last;
    this.changedAt = now;
    this.struck = struck;
    // If only the line comes or goes, the rest does not begin anew.
    if (!isNew) return;
    this.pose = pose;
    this.key = key;
    this.began = now;
    this.level = 0;
  }

  /** The disc is on its way to its other size. */
  resize(big: boolean, ms: number, now: number) {
    this.wasPlace = this.placeAt(now);
    this.place = big ? BIG : SMALL;
    this.movedAt = now;
    this.moveLasts = this.still ? 0 : ms;
  }

  /** How loud the user is. Returns whether that changes the picture. */
  hear(level: number) {
    return this.pose === "listens" && this.keep(level);
  }

  /** The same for how loud Sky-Dev is. */
  say(level: number, now: number) {
    this.toldAt = now;
    return this.pose === "speaks" && this.keep(level);
  }

  private keep(level: number) {
    const before = this.level;
    this.level = loudness(level);
    return !this.still && this.level !== before;
  }

  private placeAt(now: number): Place {
    const part = this.moveLasts <= 0 ? 1 : travels((now - this.movedAt) / this.moveLasts);
    return {
      middle: between(this.wasPlace.middle, this.place.middle, part),
      radius: between(this.wasPlace.radius, this.place.radius, part),
    };
  }

  at(now: number): Moment {
    const ms = clamp(now - this.lastAt, 0, LONGEST_STEP_MS);
    this.lastAt = now;
    const shown = Math.max(0, now - this.began);
    const isMadeUp = this.pose === "speaks" && !this.still && now - this.toldAt > SILENT_MS;
    const wanted = isMadeUp ? madeUp(shown) : this.level;
    if (this.still) this.loud = this.pose === "speaks" ? 0.6 : 0;
    // Nothing else that it shows depends on a loudness.
    else if (this.pose !== "speaks" && this.pose !== "listens") this.loud = 0;
    else this.loud = followed(this.loud, wanted, ms);
    if (Math.abs(this.loud - wanted) < LITTLE) this.loud = this.still ? this.loud : wanted;
    const isLoud = !this.still && (this.loud > 0 || wanted > 0);
    const round = this.still ? undefined : ROUND_MS[this.pose];
    // They stop where they are, and go on from there.
    if (round !== undefined) this.angle = (this.angle + (TURN * ms) / round) % TURN;

    const part = this.lasts === 0 ? 1 : clamp((now - this.changedAt) / this.lasts);
    const to = { ...lookOf(this.pose, shown, this.loud, this.still), strike: this.struck ? 1 : 0 };
    const look = this.from ? mixed(this.from, to, settles(part)) : to;
    if (part >= 1) this.from = null;
    this.last = look;

    const isMoving = now - this.movedAt < this.moveLasts;
    const isShort =
      !this.still &&
      ((this.pose === "asks" && shown < NUDGE_AFTER_MS + NUDGE_MS) ||
        (this.pose === "wrong" && shown < SHAKE_MS) ||
        (this.pose === "done" && shown < TICK_MS));
    let rate: Moment["rate"] = round === undefined ? 0 : 30;
    if (isMoving || part < 1 || isShort || isLoud) rate = 60;
    return {
      ...{ look, place: this.placeAt(now), angle: this.angle, rate },
      time: this.still ? 0 : shown,
    };
  }
}

/** Rises and falls about as syllables do, from 0.15 to 0.75. */
const madeUp = (ms: number) =>
  0.45 + 0.17 * Math.sin(ms / 95) + 0.13 * Math.sin(ms / 61 + 1) * Math.sin(ms / 410);
