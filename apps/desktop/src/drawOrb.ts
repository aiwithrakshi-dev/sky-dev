import type { Look, Moment } from "./motion";

/** The canvas, in the units of the page. It is as large as the window when the agent is big. */
export const SIZE = 168;

type Context = CanvasRenderingContext2D;
type Colour = readonly [number, number, number];

// As in the design: four lights that turn inside of a dark ball, and a thin rainbow
// around it. Each one is a little stronger on a light screen.
const NIGHT = {
  ball: [14, 14, 19],
  lights: [
    [251, 146, 60],
    [244, 114, 182],
    [167, 139, 250],
    [56, 189, 248],
  ],
  amber: [251, 191, 36],
  red: [248, 113, 113],
  green: [52, 211, 153],
} as const satisfies Palette;
const DAY = {
  ball: [30, 27, 75],
  lights: [
    [249, 115, 22],
    [236, 72, 153],
    [139, 92, 246],
    [14, 165, 233],
  ],
  amber: [245, 158, 11],
  red: [239, 68, 68],
  green: [16, 185, 129],
} as const satisfies Palette;
interface Palette {
  ball: Colour;
  lights: readonly Colour[];
  amber: Colour;
  red: Colour;
  green: Colour;
}
const RAINBOW: Colour[] = [
  [249, 115, 22],
  [236, 72, 153],
  [139, 92, 246],
  [99, 102, 241],
  [14, 165, 233],
  [16, 185, 129],
];
const WHITE: Colour = [255, 255, 255];
const SHADE: Colour = [11, 11, 16];
const TURN = 2 * Math.PI;

const colour = ([red, green, blue]: Colour, alpha = 1) =>
  `rgba(${red.toFixed()}, ${green.toFixed()}, ${blue.toFixed()}, ${alpha.toFixed(3)})`;

function circle(context: Context, x: number, y: number, radius: number) {
  context.beginPath();
  context.arc(x, y, radius, 0, TURN);
}

/** Light that fades away from a point. */
function shine(
  context: Context,
  x: number,
  y: number,
  radius: number,
  tone: Colour,
  alpha: number,
) {
  const light = context.createRadialGradient(x, y, 0, x, y, radius);
  light.addColorStop(0, colour(tone, alpha));
  light.addColorStop(0.45, colour(tone, alpha * 0.72));
  light.addColorStop(0.75, colour(tone, alpha * 0.25));
  light.addColorStop(1, colour(tone, 0));
  context.fillStyle = light;
  circle(context, x, y, radius);
  context.fill();
}

/**
 * Draws one moment on a clean canvas. `scale` is how many pixels of the canvas one unit
 * has, and `isDay` whether the screen is a light one.
 */
export function drawOrb(context: Context, moment: Moment, scale: number, isDay = false) {
  const { look, place, angle } = moment;
  const { middle, radius } = place;
  const palette = isDay ? DAY : NIGHT;
  context.setTransform(1, 0, 0, 1, 0, 0);
  context.clearRect(0, 0, context.canvas.width, context.canvas.height);
  const unit = radius * scale;
  context.setTransform(unit, 0, 0, unit, middle * scale, middle * scale);
  /** One unit of the page. */
  const px = 1 / radius;
  context.lineCap = "round";
  context.lineJoin = "round";
  context.translate(look.shake, 0);

  drawGlow(context, look, middle * px);
  context.save();
  context.scale(look.scale, look.scale);
  // A dark line outside, so that the edge is seen on every background.
  context.fillStyle = colour(SHADE, 0.55);
  circle(context, 0, 0, 1 + px);
  context.fill();

  context.save();
  circle(context, 0, 0, 1);
  context.clip();
  context.fillStyle = colour(palette.ball);
  context.fillRect(-1.1, -1.1, 2.2, 2.2);
  palette.lights.forEach((tone, index) => {
    // Orange is at the right, pink below, violet at the left and sky at the top.
    const at = angle + (index * TURN) / 4;
    // Two of them are bright while the other two rest.
    const alpha = 0.86 + 0.14 * Math.cos(2 * angle + (index % 2) * Math.PI);
    const [x, y] = [0.52 * Math.cos(at), 0.52 * Math.sin(at)];
    shine(context, x, y, 1.12, tone, look.lights * alpha);
  });
  for (const [tone, part] of [
    [palette.amber, look.amber],
    [palette.red, look.red],
    [palette.green, look.green],
  ] as const) {
    if (part < 0.005) continue;
    context.fillStyle = colour(tone, part);
    context.fillRect(-1.1, -1.1, 2.2, 2.2);
  }
  // A gleam where the light falls on it, and a little shade below.
  const gleam = context.createLinearGradient(0, -1, 0, 1);
  gleam.addColorStop(0, colour(WHITE, 0.22));
  gleam.addColorStop(0.4, colour(WHITE, 0));
  gleam.addColorStop(1, colour(SHADE, 0.16));
  context.fillStyle = gleam;
  context.fillRect(-1.1, -1.1, 2.2, 2.2);
  context.translate(0, -look.nudge);
  drawSigns(context, moment);
  context.restore();

  context.strokeStyle = rainbow(context);
  context.lineWidth = 1.6 * px;
  circle(context, 0, 0, 1 - 0.8 * px);
  context.stroke();
  context.restore();
  drawAround(context, moment, px);
}

function rainbow(context: Context) {
  const line = context.createLinearGradient(-1, 0, 1, 0);
  RAINBOW.forEach((tone, index) => {
    line.addColorStop(index / (RAINBOW.length - 1), colour(tone));
  });
  return line;
}

/** The light around it. It ends where the window does. */
function drawGlow(context: Context, look: Look, reach: number) {
  const tone: Colour = [look.glowRed, look.glowGreen, look.glowBlue];
  const light = context.createRadialGradient(0, 0, 0.85, 0, 0, reach);
  light.addColorStop(0, colour(tone, look.glow));
  light.addColorStop(0.5, colour(tone, look.glow * 0.42));
  light.addColorStop(1, colour(tone, 0));
  context.fillStyle = light;
  circle(context, 0, 0, reach);
  context.fill();
}

/** A sign in white, with a soft dark edge so that it is seen on every colour. */
function sign(context: Context, alpha: number, width: number, path: () => void) {
  if (alpha < 0.01) return;
  context.beginPath();
  path();
  context.strokeStyle = colour(SHADE, 0.22 * alpha);
  context.lineWidth = width + 0.06;
  context.stroke();
  context.strokeStyle = colour(WHITE, alpha);
  context.lineWidth = width;
  context.stroke();
}

/** Half of how high the five bars are while it is quiet. */
const BARS = [0.09, 0.17, 0.26, 0.17, 0.09];

function drawSigns(context: Context, { look, time }: Moment) {
  BARS.forEach((half, index) => {
    const x = (index - 2) * 0.2;
    // Neighbours do not move together, as in a voice.
    const own = 0.75 + 0.45 * Math.sin(time / (62 + 9 * index) + 1.7 * index);
    const height = half * (0.7 + 1.1 * look.loud * own);
    sign(context, look.bars, 0.105, () => {
      context.moveTo(x, -height);
      context.lineTo(x, height);
    });
  });
  for (const index of [0, 1, 2]) {
    const own = time === 0 ? 1 : 0.65 + 0.35 * Math.cos(time / 80 - 0.9 * index);
    sign(context, look.dots * own, 0.125, () => {
      context.moveTo((index - 1) * 0.24, 0);
      context.lineTo((index - 1) * 0.24, 0.001);
    });
  }
  // Its own arrow, and the hand of the user, which points up.
  const bob = time === 0 ? 0 : 0.03 * Math.sin(time / 80);
  filled(context, look.arrow, [
    [-0.24, -0.28 + bob],
    [0, 0.31 + bob],
    [0.085, 0.06 + bob],
    [0.33, -0.03 + bob],
  ]);
  filled(context, look.hand, [
    [0, -0.34],
    [0.3, -0.02],
    [0.12, -0.02],
    [0.12, 0.32],
    [-0.12, 0.32],
    [-0.12, -0.02],
    [-0.3, -0.02],
  ]);
  sign(context, look.question, 0.13, () => {
    context.arc(0, -0.17, 0.2, Math.PI * 1.03, Math.PI * 0.28);
    context.quadraticCurveTo(0, 0.05, 0, 0.13);
    context.moveTo(0, 0.38);
    context.lineTo(0, 0.381);
  });
  sign(context, look.exclamation, 0.14, () => {
    context.moveTo(0, -0.38);
    context.lineTo(0, 0.08);
    context.moveTo(0, 0.36);
    context.lineTo(0, 0.361);
  });
  sign(context, look.pause, 0.16, () => {
    context.moveTo(-0.17, -0.22);
    context.lineTo(-0.17, 0.22);
    context.moveTo(0.17, -0.22);
    context.lineTo(0.17, 0.22);
  });
  sign(context, look.check, 0.12, () => {
    context.moveTo(-0.3, 0.02);
    context.lineTo(-0.09, 0.23);
    context.lineTo(0.32, -0.21);
  });
  sign(context, look.strike, 0.1, () => {
    context.moveTo(-0.5, 0.52);
    context.lineTo(0.5, -0.52);
  });
}

function filled(context: Context, alpha: number, points: readonly (readonly [number, number])[]) {
  if (alpha < 0.01) return;
  context.beginPath();
  for (const [x, y] of points) context.lineTo(x, y);
  context.closePath();
  context.fillStyle = colour(WHITE, alpha);
  context.fill();
  // Round corners.
  context.strokeStyle = colour(WHITE, alpha);
  context.lineWidth = 0.05;
  context.stroke();
}

/** Rings for a voice, an arc while it thinks, and a spark while it works. */
function drawAround(context: Context, { look, angle, time }: Moment, px: number) {
  if (look.ring > 0.01 && time > 0) {
    for (const later of [0, 0.5]) {
      const part = (time / 1400 + later) % 1;
      context.strokeStyle = colour(
        [look.glowRed, look.glowGreen, look.glowBlue],
        0.7 * look.ring * (1 - part),
      );
      context.lineWidth = 1.5 * px;
      circle(context, 0, 0, 1 + 0.36 * part);
      context.stroke();
    }
  }
  const way = 1 + 6 * px;
  if (look.arc > 0.01) {
    context.strokeStyle = colour([129, 140, 248], 0.95 * look.arc);
    context.lineWidth = 2.5 * px;
    context.beginPath();
    context.arc(0, 0, way, angle, angle + 1.7);
    context.stroke();
  }
  if (look.spark > 0.01) {
    // Twice as fast as the lights, from the top on.
    const at = 2 * angle - TURN / 4;
    const [x, y] = [way * Math.cos(at), way * Math.sin(at)];
    shine(context, x, y, 9 * px, [56, 189, 248], 0.8 * look.spark);
    context.fillStyle = colour(WHITE, look.spark);
    circle(context, x, y, 3.2 * px);
    context.fill();
  }
}
