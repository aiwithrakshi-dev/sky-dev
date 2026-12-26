import type { Point, Rect } from "./ipc";

export interface Size {
  width: number;
  height: number;
}

export interface NoteToPlace {
  /** What the note is about. */
  about: Rect;
  size: Size;
  /** How far away from it the note begins. */
  gap: number;
}

/** Between a note and the edge of the display. */
const EDGE = 12;
/**
 * How much further away a note may go where it is crowded, such as beside the
 * tabs of a ribbon. Then an arrow says what it is about.
 */
const FURTHER = [0, 50, 100, 150, 200, 300, 400];

/**
 * Finds a place for each note: beside what it is about, whole on the display,
 * and as far as possible over nothing that someone has to see. The first note
 * has the first choice, so it stays where it is when another one is added.
 */
export function placeNotes(notes: NoteToPlace[], page: Size, avoid: Rect[]): Rect[] {
  const seen = [...avoid, ...notes.map(({ about }) => about)];
  return notes.map((note) => {
    let best: Rect | null = null;
    let least = Infinity;
    for (const further of FURTHER) {
      for (const place of beside({ ...note, gap: note.gap + further }, page)) {
        const covered = covers(place, seen);
        if (covered < least) [best, least] = [place, covered];
      }
      if (least === 0) break;
    }
    const place = best ?? { x: EDGE, y: EDGE, ...note.size };
    seen.push(place);
    return place;
  });
}

/** The places around something, the best one first, moved onto the display. */
function beside({ about, size, gap }: NoteToPlace, page: Size): Rect[] {
  const { width, height } = size;
  const middle = middleOf(about);
  const [before, over] = [about.x - gap - width, about.y - gap - height];
  const [after, under] = [about.x + about.width + gap, about.y + about.height + gap];
  const at = (x: number, y: number): Rect => ({
    x: within(x, EDGE, page.width - EDGE - width),
    y: within(y, EDGE, page.height - EDGE - height),
    width,
    height,
  });
  return [
    at(middle.x - width / 2, under),
    at(middle.x - width / 2, over),
    at(after, middle.y - height / 2),
    at(before, middle.y - height / 2),
    at(after, under),
    at(before, under),
    at(after, over),
    at(before, over),
  ];
}

/** Words in a narrower note are hard to read. */
const NARROW = 180;

/** How wide a note may be that is to fit beside something, on a page this wide. */
export const roomBeside = ({ x, width }: Rect, page: number, gap: number) =>
  Math.max(NARROW, Math.max(x, page - x - width) - gap - EDGE);

/** Between words about no place in particular and the ends of the display. */
const [HIGH, LOW] = [24, 144];

/**
 * Finds a place for words about no place in particular: at the end of the
 * display that they are meant for, or at the other one, or at a side, wherever
 * they lie over the least of what someone has to see. Of what they are to
 * `avoid`, such as the agent, they keep to the inner side.
 */
export function placeCaption(
  size: Size,
  page: Size,
  onTop: boolean,
  avoid: Rect[],
  marked: Rect[],
): Rect {
  const seen = [...avoid, ...marked];
  const isHigh = ({ y, height }: Rect) => y + height / 2 < page.height / 2;
  const above = avoid.filter(isHigh).map(({ y, height }) => y + height + EDGE);
  const below = avoid.filter((area) => !isHigh(area)).map(({ y }) => y - EDGE);
  const high = Math.max(HIGH, ...above);
  const low = Math.min(page.height - LOW, ...below) - size.height;
  const ends = onTop ? [high, low] : [low, high];
  const sides = [
    (page.width - size.width) / 2,
    EDGE,
    Math.max(EDGE, page.width - EDGE - size.width),
  ];
  const places = sides.flatMap((x) => ends.map((y) => ({ x, y: Math.max(EDGE, y), ...size })));
  const [first = { x: EDGE, y: EDGE, ...size }, ...others] = places;
  return others.reduce(
    (best, place) => (covers(place, seen) < covers(best, seen) ? place : best),
    first,
  );
}

/** Something too large for its room begins at the start of it. */
const within = (value: number, least: number, most: number) =>
  Math.max(least, Math.min(value, most));

const middleOf = ({ x, y, width, height }: Rect): Point => ({
  x: x + width / 2,
  y: y + height / 2,
});

/** How much of these a rectangle lies over. */
export const covers = (rect: Rect, others: Rect[]) =>
  others.reduce((sum, other) => {
    const width = Math.min(rect.x + rect.width, other.x + other.width) - Math.max(rect.x, other.x);
    const height =
      Math.min(rect.y + rect.height, other.y + other.height) - Math.max(rect.y, other.y);
    return sum + Math.max(0, width) * Math.max(0, height);
  }, 0);

/** How far two rectangles are apart. */
export function distance(one: Rect, other: Rect): number {
  const [right, down] = [
    Math.max(one.x, other.x) - Math.min(one.x + one.width, other.x + other.width),
    Math.max(one.y, other.y) - Math.min(one.y + one.height, other.y + other.height),
  ];
  return Math.hypot(Math.max(0, right), Math.max(0, down));
}

/** Where the way from the middle of a rectangle to a point leaves it. */
export function edgeTowards(rect: Rect, to: Point): Point {
  const from = middleOf(rect);
  const [right, down] = [to.x - from.x, to.y - from.y];
  // How far along the way the first edge is. Without a way there is no edge.
  const part = Math.min(
    right === 0 ? 1 : rect.width / 2 / Math.abs(right),
    down === 0 ? 1 : rect.height / 2 / Math.abs(down),
    1,
  );
  return { x: from.x + right * part, y: from.y + down * part };
}

/** The same rectangle with some room around it. */
export const grown = ({ x, y, width, height }: Rect, room: number): Rect => ({
  x: x - room,
  y: y - room,
  width: width + 2 * room,
  height: height + 2 * room,
});

/** The smallest rectangle around two others. */
export function around(one: Rect, other: Rect): Rect {
  const [x, y] = [Math.min(one.x, other.x), Math.min(one.y, other.y)];
  return {
    x,
    y,
    width: Math.max(one.x + one.width, other.x + other.width) - x,
    height: Math.max(one.y + one.height, other.y + other.height) - y,
  };
}

/** Small squares along a line, for keeping notes off it. */
export function along([start, end]: [Point, Point]): Rect[] {
  const count = Math.ceil(Math.hypot(end.x - start.x, end.y - start.y) / 20);
  return Array.from({ length: count }, (_, index) => {
    const part = index / count;
    const [x, y] = [start.x + (end.x - start.x) * part, start.y + (end.y - start.y) * part];
    return { x: x - 10, y: y - 10, width: 20, height: 20 };
  });
}

/** From the edge of one rectangle to the edge of another. */
export function between(from: Rect, to: Rect): [Point, Point] {
  return [edgeTowards(from, middleOf(to)), edgeTowards(to, middleOf(from))];
}
