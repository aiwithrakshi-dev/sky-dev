import { expect, test } from "vitest";

import { bezier, BIG, followed, loudness, Motion, SMALL, type Moment } from "./motion";
import type { Pose } from "./pose";

/** Plays a while at 60 pictures a second, and returns the last moment. */
function play(motion: Motion, from: number, to: number, each: (now: number) => void = () => {}) {
  let moment: Moment = motion.at(from);
  for (let now = from; now <= to; now += 1000 / 60) {
    each(now);
    moment = motion.at(now);
  }
  return moment;
}

/** It has been awake for a while. */
function awake() {
  const motion = new Motion();
  motion.show("listens", false, "", 0);
  motion.resize(true, 0, 0);
  play(motion, 0, 1000);
  return motion;
}

test("a quiet room does not move it, and a loud voice moves it fully", () => {
  expect(loudness(0)).toBe(0);
  expect(loudness(0.2)).toBe(0);
  expect(loudness(0.5)).toBeCloseTo(0.5);
  expect(loudness(1)).toBe(1);
});

test("follows a loudness quickly, and lets go of it softly", () => {
  // After the time it is named for, about two thirds of the way are done.
  expect(followed(0, 1, 60)).toBeCloseTo(0.632, 3);
  expect(followed(1, 0, 220)).toBeCloseTo(0.368, 3);
  // How often it is asked makes no difference.
  expect(followed(followed(0, 1, 20), 1, 40)).toBeCloseTo(followed(0, 1, 60), 6);
});

test("draws the curves that CSS knows", () => {
  const line = bezier(0, 0, 1, 1);
  const ease = bezier(0.25, 0.1, 0.25, 1);
  for (const x of [0, 0.2, 0.5, 0.9, 1]) expect(line(x)).toBeCloseTo(x, 4);
  expect(ease(0.5)).toBeCloseTo(0.8024, 3);
  expect(ease(-1)).toBe(0);
  expect(ease(2)).toBe(1);
});

test("goes from one size to the other, and stands still there", () => {
  const motion = new Motion();
  motion.show("sleeps", false, "", 0);
  expect(motion.at(0)).toMatchObject({ place: SMALL, rate: 0 });
  motion.resize(true, 300, 100);
  expect(motion.at(100).place).toEqual(SMALL);
  const half = motion.at(250);
  expect(half.rate).toBe(60);
  expect(half.place.radius).toBeGreaterThan(SMALL.radius);
  expect(half.place.radius).toBeLessThan(BIG.radius);
  // It turns back from where it is.
  motion.resize(false, 300, 250);
  expect(motion.at(250).place).toEqual(half.place);
  expect(motion.at(550)).toMatchObject({ place: SMALL, rate: 0 });
});

test("asleep it stands still, and awake its lights turn", () => {
  const motion = new Motion();
  motion.show("sleeps", false, "", 0);
  expect(play(motion, 0, 1000)).toMatchObject({ rate: 0, angle: 0, look: { bars: 0 } });
  motion.show("listens", false, "", 1000);
  const waking = play(motion, 1000, 1100);
  expect(waking.look.bars).toBeGreaterThan(0);
  expect(waking.look.bars).toBeLessThan(1);
  const moment = play(motion, 1100, 2000);
  expect(moment).toMatchObject({ rate: 30, look: { bars: 1, loud: 0 } });
  expect(moment.angle).toBeGreaterThan(waking.angle);
});

test("the bars follow the loudness of the user, and rest in between", () => {
  const motion = awake();
  const quiet = motion.at(1000);
  expect(quiet).toMatchObject({ rate: 30, look: { loud: 0, ring: 0 } });
  motion.hear(0.75);
  const loud = play(motion, 1000, 1300);
  expect(loud.rate).toBe(60);
  expect(loud.look.loud).toBeGreaterThan(0.8);
  expect(loud.look.glow).toBeGreaterThan(quiet.look.glow);
  motion.hear(0.1);
  expect(play(motion, 2010, 4000)).toMatchObject({ rate: 30, look: { loud: 0, ring: 0 } });
});

test("moves with its own voice, also with one that does not say how loud it is", () => {
  const motion = awake();
  motion.show("speaks", false, "", 1000);
  const loud = play(motion, 1000, 1500, (now) => {
    motion.say(0.7, now);
  });
  expect(loud.rate).toBe(60);
  expect(loud.look.scale).toBeGreaterThan(1.03);
  // A pause between two sentences.
  const pause = play(motion, 1600, 4000, (now) => {
    motion.say(0, now);
  });
  expect(pause).toMatchObject({ rate: 30, look: { loud: 0, scale: 1 } });
  const heights = [5000, 5150, 5300, 5450].map((now) => play(motion, now - 150, now).look.loud);
  expect(new Set(heights.map((height) => height.toFixed(3))).size).toBe(4);
});

test("thinks and works in slow motion, and its lights go on from where they were", () => {
  for (const pose of ["thinks", "works"] as Pose[]) {
    const motion = awake();
    const before = motion.at(1000).angle;
    motion.show(pose, false, "", 1000);
    expect(motion.at(1001).angle, pose).toBeCloseTo(before, 1);
    expect(play(motion, 1001, 3000).rate, pose).toBe(30);
  }
});

test("shakes once when something is wrong, and jumps once when it is done", () => {
  const motion = awake();
  motion.show("wrong", false, "", 1000);
  let shake = 0;
  play(motion, 1000, 1600, (now) => {
    shake = Math.max(shake, motion.at(now).look.shake);
  });
  expect(shake).toBeGreaterThan(0.02);
  expect(motion.at(2000)).toMatchObject({ rate: 0, look: { shake: 0, red: 1, exclamation: 1 } });
  motion.show("done", false, "", 2000);
  expect(play(motion, 2000, 3000)).toMatchObject({
    rate: 0,
    look: { green: 1, check: 1, scale: 1 },
  });
});

test("nudges once for each question", () => {
  const motion = awake();
  const highest = (from: number) => {
    let nudge = 0;
    play(motion, from, from + 1000, (now) => {
      nudge = Math.max(nudge, motion.at(now).look.nudge);
    });
    return nudge;
  };
  motion.show("asks", false, "7", 1000);
  expect(highest(1000)).toBeGreaterThan(0.09);
  expect(motion.at(2000)).toMatchObject({ rate: 0, look: { nudge: 0, question: 1 } });
  motion.show("asks", false, "7", 2000);
  expect(highest(2000)).toBe(0);
  motion.show("asks", false, "8", 3000);
  expect(highest(3000)).toBeGreaterThan(0.09);
});

test("with less motion, every pose stands still at once and looks different", () => {
  const poses: Pose[] = [
    ...(["sleeps", "listens", "deaf", "thinks", "speaks"] as const),
    ...(["works", "asks", "yourTurn", "paused", "wrong", "done"] as const),
  ];
  const looks = poses.map((pose) => {
    const motion = new Motion();
    motion.still = true;
    motion.show("listens", false, "", 0);
    motion.at(0);
    motion.show(pose, pose === "deaf", "", 10);
    motion.resize(true, 300, 10);
    const moment = motion.at(10);
    expect(moment, pose).toMatchObject({ rate: 0, place: BIG });
    // Loud or not, it does not move.
    motion.hear(0.9);
    motion.say(0.9, 20);
    expect(motion.at(500).look, pose).toEqual(moment.look);
    // The same without what has to do with colour only.
    const { bars, dots, arrow, hand, question, exclamation, pause, check, strike } = moment.look;
    return JSON.stringify([
      ...[bars, dots, arrow, hand, question, exclamation, pause, check, strike],
      // The voice of the user makes rings, and its own makes it larger.
      pose === "speaks",
    ]);
  });
  expect(new Set(looks).size).toBe(poses.length);
});
