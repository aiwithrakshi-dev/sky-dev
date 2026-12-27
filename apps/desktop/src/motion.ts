import type { Pose } from "./pose";

// How the agent moves, as numbers only. drawOrb.ts makes a picture of them. All
// lengths are in radii of the disc, from its middle, and y grows downwards.

/** One moment of the agent. Any two can be mixed, so every pose can become any other. */
export interface Look {
  /** How light it is, from night to day. */
  day: number;
  /** Where the middle of the horizon is. */
  horizon: number;
  /** How far the loudness of the user lifts it. */
  bulge: number;
  /** How high the waves are that Sky-Dev's own voice makes. */
  wave: number;
  /** How wide the horizon is broken. */
  gap: number;
  sunX: number;
  sunY: number;
  sunR: number;
  /** How far the light of the sun reaches. */
  glow: number;
  /** Two smaller suns that follow it along the horizon, and how much of them is seen. */
  nearX: number;
  farX: number;
  follow: number;
  /** The way behind it along the rim, and how much of that is seen. */
  trail: number;
  /** How much is seen of each sign. */
  question: number;
  exclamation: number;
  bars: number;
  strike: number;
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
  /** How far the waves have moved, in radians. */
  phase: number;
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

/** The horizon of a small world falls off to both sides. */
const CURVE = 0.3;
export function horizonAt({ horizon, bulge, wave }: Look, phase: number, x: number) {
  const inside = clamp(1 - x * x);
  const waves = 0.62 * Math.sin(5.2 * x - phase) + 0.38 * Math.sin(8.6 * x + 1.7 * phase);
  return horizon + CURVE * x * x - bulge * Math.exp(-((x / 0.42) ** 2)) + wave * inside * waves;
}

const SUN = 0.17;
const REST: Look = {
  day: 0.75,
  horizon: 0.14,
  bulge: 0,
  wave: 0,
  gap: 0,
  sunX: 0,
  sunY: -0.3,
  sunR: SUN,
  glow: 0.95,
  nearX: 0,
  farX: 0,
  follow: 0,
  trail: 0,
  question: 0,
  exclamation: 0,
  bars: 0,
  strike: 0,
  nudge: 0,
};

/** Where a sun is that rolls along the horizon. */
const rolling = (x: number, r: number) => REST.horizon + CURVE * x * x - r - 0.07;

/** There and back takes twice this. */
const THINKS_MS = 1400;
const ROUND_MS = 2400;
const NUDGE_MS = 250;
/** The question mark is there first. */
const NUDGE_AFTER_MS = 170;
const TURN = 2 * Math.PI;

/** What a pose looks like a while after it began. `still` is for reduced motion. */
function lookOf(pose: Pose, ms: number, loud: number, still: boolean): Look {
  switch (pose) {
    case "sleeps":
      return { ...REST, day: 0, horizon: 0.2, sunY: 0.2, sunR: 0.24, glow: 0.7 };
    case "deaf":
      return { ...REST, day: 0.3, glow: 0.6 };
    case "listens":
      return {
        ...REST,
        day: 0.75 + 0.25 * loud,
        bulge: 0.3 * loud,
        sunY: REST.sunY - 0.22 * loud,
        glow: REST.glow + 0.35 * loud,
      };
    case "thinks": {
      const x = (later: number) => 0.58 * Math.sin((Math.PI * (ms - later)) / THINKS_MS);
      const [sunX, nearX, farX] = still ? [0.42, 0.02, -0.32] : [x(0), x(210), x(400)];
      return { ...REST, sunX, sunY: rolling(sunX, SUN), nearX, farX, follow: 1 };
    }
    case "speaks":
      return {
        ...REST,
        day: 0.9,
        horizon: 0.2,
        wave: 0.05 + 0.27 * loud,
        sunY: -0.38,
        glow: REST.glow + 0.3 * loud,
      };
    case "works": {
      // It starts at the top, where it was before.
      const angle = (still ? 0.12 : ms / ROUND_MS) * TURN - Math.PI / 2;
      return {
        ...REST,
        sunX: 0.7 * Math.cos(angle),
        sunY: 0.7 * Math.sin(angle),
        sunR: 0.13,
        glow: 0.7,
        trail: 1,
      };
    }
    case "asks": {
      const part = still ? 0 : clamp((ms - NUDGE_AFTER_MS) / NUDGE_MS);
      return {
        ...REST,
        day: 0.45,
        horizon: 0.62,
        sunY: 0.36,
        sunR: 0.105,
        glow: 0.5,
        question: 1,
        nudge: part < 1 ? 0.1 * Math.sin(Math.PI * part) : 0,
      };
    }
    case "yourTurn":
      return { ...REST, sunX: 0.62, sunY: rolling(0.62, 0.15), sunR: 0.15 };
    case "paused":
      return { ...REST, day: 0.35, horizon: 0.52, sunY: -0.08, sunR: 0, glow: 0.7, bars: 1 };
    case "wrong":
      return {
        ...REST,
        day: 0.25,
        horizon: 0.54,
        gap: 0.44,
        sunY: 0.24,
        sunR: 0.105,
        glow: 0.5,
        exclamation: 1,
      };
  }
}

function mixed(from: Look, to: Look, part: number): Look {
  if (part >= 1) return to;
  const look = { ...to };
  for (const key of Object.keys(to) as (keyof Look)[])
    look[key] = between(from[key], to[key], part);
  return look;
}

/** From one pose to another. Waking takes a little longer: the sun rises. */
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
  private phase = 0;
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
    // The waves run while it can be heard, and stop where they are.
    if (this.pose === "speaks" && isLoud) this.phase += (ms / 1000) * between(3, 9, this.loud);

    const part = this.lasts === 0 ? 1 : clamp((now - this.changedAt) / this.lasts);
    const to = { ...lookOf(this.pose, shown, this.loud, this.still), strike: this.struck ? 1 : 0 };
    const look = this.from ? mixed(this.from, to, settles(part)) : to;
    if (part >= 1) this.from = null;
    this.last = look;

    const isMoving = now - this.movedAt < this.moveLasts;
    const isNudged = this.pose === "asks" && !this.still && shown < NUDGE_AFTER_MS + NUDGE_MS;
    let rate: Moment["rate"] = 0;
    if (!this.still && (this.pose === "thinks" || this.pose === "works")) rate = 30;
    if (isMoving || part < 1 || isNudged) rate = 60;
    else if (isLoud && (this.pose === "speaks" || this.loud !== wanted)) rate = 60;
    return { look, place: this.placeAt(now), phase: this.phase, rate };
  }
}

/** Rises and falls about as syllables do, from 0.15 to 0.75. */
const madeUp = (ms: number) =>
  0.45 + 0.17 * Math.sin(ms / 95) + 0.13 * Math.sin(ms / 61 + 1) * Math.sin(ms / 410);
