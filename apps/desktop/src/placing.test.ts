import { expect, test } from "vitest";

import type { Rect } from "./ipc";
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

const PAGE = { width: 1280, height: 720 };
const NOTE = { width: 200, height: 60 };
const rect = (x: number, y: number, width: number, height: number): Rect => ({
  x,
  y,
  width,
  height,
});
const place = (about: Rect, avoid: Rect[] = [], page = PAGE) =>
  placeNotes([{ about, size: NOTE, gap: 10 }], page, avoid)[0];
const isInside = (note: Rect, page = PAGE) =>
  note.x >= 0 &&
  note.y >= 0 &&
  note.x + note.width <= page.width &&
  note.y + note.height <= page.height;

test("a note goes below what it is about, or to the next side that is free", () => {
  const button = rect(600, 300, 80, 30);
  const below = rect(540, 340, 200, 60);
  const above = rect(540, 230, 200, 60);
  const right = rect(690, 285, 200, 60);
  const left = rect(390, 285, 200, 60);
  // Something under the button, above it and beside it.
  const [under, over, beside] = [
    rect(600, 350, 80, 40),
    rect(600, 240, 80, 40),
    rect(700, 300, 80, 30),
  ];
  expect(place(button)).toEqual(below);
  expect(place(button, [under])).toEqual(above);
  expect(place(button, [under, over])).toEqual(right);
  expect(place(button, [under, over, beside])).toEqual(left);
  // With no free side, further away on the one that has room.
  const full = [rect(0, 0, 535, 720), rect(745, 0, 535, 720), rect(535, 335, 210, 385)];
  expect(place(button, [...full, rect(540, 230, 200, 5)])).toEqual({ ...above, y: 130 });
  // With no room anywhere, where it hides the least.
  const everything = rect(0, 0, 1280, 720);
  expect(place(button, [everything, everything, rect(0, 0, 1280, 335)])).toEqual(below);
});

test("a note stays on the display and off what it is about, wherever that is", () => {
  const controls = [0, 300, 1230].flatMap((x) => [0, 340, 690].map((y) => rect(x, y, 50, 30)));
  // Half of a display at 200 percent scaling is little room in page units.
  for (const page of [PAGE, { width: 960, height: 540 }]) {
    for (const about of controls) {
      const target = rect(
        Math.min(about.x, page.width - 50),
        Math.min(about.y, page.height - 30),
        50,
        30,
      );
      const note = place(target, [], page);
      expect(note && isInside(note, page), JSON.stringify(target)).toBe(true);
      expect(note && covers(note, [target]), JSON.stringify(target)).toBe(0);
    }
  }
});

test("a note about the whole display is still on it", () => {
  const note = place(rect(0, 0, 1280, 720));
  expect(note && isInside(note)).toBe(true);
  // One that is larger than the display begins where the display does.
  const [large] = placeNotes(
    [{ about: rect(0, 0, 10, 10), size: { width: 2000, height: 900 }, gap: 10 }],
    PAGE,
    [],
  );
  expect(large).toMatchObject({ x: 12, y: 12 });
});

test("words about no place in particular lie on nothing that is marked", () => {
  const size = { width: 660, height: 74 };
  const at = (onTop: boolean, marked: Rect[], avoid: Rect[] = []) =>
    placeCaption(size, PAGE, onTop, avoid, marked);
  const [top, bottom] = [rect(310, 24, 660, 74), rect(310, 502, 660, 74)];
  expect(at(false, [])).toEqual(bottom);
  expect(at(true, [])).toEqual(top);
  // The tab of a ribbon, and a button in a dialog.
  const [tab, save] = [rect(600, 40, 60, 30), rect(770, 520, 80, 30)];
  expect(at(true, [tab])).toEqual(bottom);
  expect(at(false, [save])).toEqual(top);
  // Something in the middle at both ends.
  expect(at(true, [tab, save])).toEqual({ ...bottom, x: 12 });
  // The agent or the small button may stand at either end, and stays readable.
  const [high, low] = [rect(318, 24, 644, 84), rect(318, 552, 644, 156)];
  expect(at(true, [], [high])).toEqual({ ...top, y: 120 });
  expect(at(false, [], [low])).toEqual({ ...bottom, y: 466 });
  // Nothing is ever outside of the display.
  for (const page of [PAGE, { width: 640, height: 300 }]) {
    for (const onTop of [true, false]) {
      const small = { width: Math.min(size.width, page.width - 32), height: 74 };
      expect(isInside(placeCaption(small, page, onTop, [], [tab, save]), page)).toBe(true);
    }
  }
});

test("words beside a large window use the room that is left there", () => {
  // The Start menu of Windows, on a display of 1920 points at 150 percent.
  const menu = rect(320, 12, 640, 648);
  const width = Math.min(320, roomBeside(menu, PAGE.width, 10));
  expect(width).toBe(298);
  const [note] = placeNotes([{ about: menu, size: { width, height: 90 }, gap: 10 }], PAGE, []);
  expect(note && covers(note, [menu])).toBe(0);
  expect(note && isInside(note)).toBe(true);
  // Where hardly any is left, they stay wide enough to be read.
  expect(roomBeside(rect(10, 10, 1260, 700), PAGE.width, 10)).toBe(180);
});

test("notes keep off each other and off everything that is marked", () => {
  // Buttons in a row, as in a toolbar.
  const buttons = [0, 1, 2, 3].map((index) => rect(400 + index * 90, 200, 80, 30));
  const notes = placeNotes(
    buttons.map((about) => ({ about, size: NOTE, gap: 10 })),
    PAGE,
    [],
  );
  notes.forEach((note, index) => {
    const others = notes.filter((_, other) => other !== index);
    expect(covers(note, [...others, ...buttons]), `note ${index.toString()}`).toBe(0);
  });
  // The first ones do not move when another one comes.
  const fewer = placeNotes(
    buttons.slice(0, 3).map((about) => ({ about, size: NOTE, gap: 10 })),
    PAGE,
    [],
  );
  expect(notes.slice(0, 2)).toEqual(fewer.slice(0, 2));
});

test("a line goes from edge to edge", () => {
  const [note, button] = [rect(0, 0, 100, 40), rect(300, 0, 100, 40)];
  expect(between(note, button)).toEqual([
    { x: 100, y: 20 },
    { x: 300, y: 20 },
  ]);
  // Straight down, where there is no way to the side.
  expect(edgeTowards(button, { x: 350, y: 400 })).toEqual({ x: 350, y: 40 });
  // From the inside, the way ends before the edge.
  expect(edgeTowards(button, { x: 360, y: 20 })).toEqual({ x: 360, y: 20 });
  expect(edgeTowards(button, { x: 350, y: 20 })).toEqual({ x: 350, y: 20 });
});

test("a line can be kept free of notes", () => {
  const squares = along([
    { x: 0, y: 0 },
    { x: 100, y: 0 },
  ]);
  expect(squares).toHaveLength(5);
  expect(covers(rect(40, -5, 20, 10), squares)).toBeGreaterThan(0);
  expect(covers(rect(40, 30, 20, 10), squares)).toBe(0);
  expect(
    along([
      { x: 5, y: 5 },
      { x: 5, y: 5 },
    ]),
  ).toEqual([]);
});

test("rectangles grow, and are put around others", () => {
  expect(grown(rect(10, 20, 30, 40), 5)).toEqual(rect(5, 15, 40, 50));
  expect(around(rect(10, 20, 30, 40), rect(50, 0, 10, 10))).toEqual(rect(10, 0, 50, 60));
});

test("where it is crowded, a note goes further away", () => {
  const large = { width: 300, height: 90 };
  const row = (count: number, width: number, gap: number) =>
    Array.from({ length: count }, (_, index) => rect(200 + index * (width + gap), 60, width, 30));
  for (const [name, controls] of [
    ["the tabs of a ribbon", row(3, 60, 4)],
    ["a toolbar", row(8, 32, 6)],
    [
      "a column of buttons",
      Array.from({ length: 5 }, (_, index) => rect(560, 100 + index * 44, 160, 32)),
    ],
  ] as const) {
    const notes = placeNotes(
      controls.map((about) => ({ about, size: large, gap: 10 })),
      { width: 1920, height: 1040 },
      [],
    );
    notes.forEach((note, index) => {
      const others = notes.filter((_, other) => other !== index);
      expect(covers(note, [...others, ...controls]), `${name}, ${index.toString()}`).toBe(0);
    });
  }
});

test("rectangles are as far apart as their nearest edges", () => {
  const button = rect(100, 100, 50, 20);
  expect(distance(button, rect(110, 105, 10, 10))).toBe(0);
  expect(distance(button, rect(160, 100, 10, 20))).toBe(10);
  expect(distance(button, rect(100, 60, 50, 20))).toBe(20);
  expect(distance(button, rect(153, 124, 5, 5))).toBe(5);
});
