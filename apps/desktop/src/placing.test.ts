import { expect, test } from "vitest";

import type { Rect } from "./ipc";
import { along, around, between, covers, edgeTowards, grown, placeNotes } from "./placing";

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
  expect(place(button)).toEqual(below);
  expect(place(button, [below])).toEqual(above);
  expect(place(button, [below, above])).toEqual(right);
  expect(place(button, [below, above, right])).toEqual(left);
  // With no free side, the one where it hides the least.
  const full = [rect(0, 0, 535, 720), rect(745, 0, 535, 720), rect(535, 335, 210, 385)];
  expect(place(button, [...full, rect(540, 230, 200, 5)])).toEqual(above);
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
