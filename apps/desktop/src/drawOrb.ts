import { horizonAt, type Look, type Moment } from "./motion";

/** The canvas, in the units of the page. It is as large as the window when the agent is big. */
export const SIZE = 168;

type Context = CanvasRenderingContext2D;
type Colour = readonly [number, number, number];

const NIGHT = { top: [3, 26, 31], low: [15, 82, 80], ground: [4, 40, 43] } as const;
const DAY = { top: [9, 78, 78], low: [30, 160, 146], ground: [6, 70, 68] } as const;
const DEEP: Colour = [2, 22, 26];
/** The light of the sun, and what it falls on. */
const LIGHT: Colour = [178, 250, 236];
const SUN: Colour = [255, 253, 240];
/** The line outside. With the light rim inside, the edge is seen on every background. */
const EDGE: Colour = [2, 20, 23];

const colour = ([red, green, blue]: Colour, alpha = 1) =>
  `rgba(${red.toFixed()}, ${green.toFixed()}, ${blue.toFixed()}, ${alpha.toFixed(3)})`;
const mix = (from: Colour, to: Colour, part: number): Colour => [
  from[0] + (to[0] - from[0]) * part,
  from[1] + (to[1] - from[1]) * part,
  from[2] + (to[2] - from[2]) * part,
];

function circle(context: Context, x: number, y: number, radius: number) {
  context.beginPath();
  context.arc(x, y, radius, 0, 2 * Math.PI);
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
  light.addColorStop(0.3, colour(tone, alpha * 0.48));
  light.addColorStop(0.65, colour(tone, alpha * 0.12));
  light.addColorStop(1, colour(tone, 0));
  context.fillStyle = light;
  circle(context, x, y, radius);
  context.fill();
}

/** Goes along the horizon, from one x to another. */
function follow(context: Context, moment: Moment, from: number, to: number) {
  const steps = 28;
  for (let step = 0; step <= steps; step++) {
    const x = from + ((to - from) * step) / steps;
    context.lineTo(x, horizonAt(moment.look, moment.phase, x));
  }
}

/**
 * Draws one moment on a clean canvas: a small world with a horizon and a sun, as
 * in Sky-Dev's sign. `scale` is how many pixels of the canvas one unit has.
 */
export function drawOrb(context: Context, moment: Moment, scale: number) {
  const { look, place } = moment;
  const { middle, radius } = place;
  context.setTransform(1, 0, 0, 1, 0, 0);
  context.clearRect(0, 0, context.canvas.width, context.canvas.height);
  const unit = radius * scale;
  context.setTransform(unit, 0, 0, unit, middle * scale, middle * scale);
  /** One unit of the page. */
  const px = 1 / radius;
  context.lineCap = "round";
  context.lineJoin = "round";

  // A soft shadow. It ends before the window does.
  const reach = 1 + 7.5 * px;
  const shadow = context.createRadialGradient(0, 0, 0.94, 0, 0, reach);
  shadow.addColorStop(0, colour(EDGE, 0.42));
  shadow.addColorStop(0.45, colour(EDGE, 0.13));
  shadow.addColorStop(1, colour(EDGE, 0));
  context.fillStyle = shadow;
  circle(context, 0, 0, reach);
  context.fill();
  context.fillStyle = colour(EDGE, 0.85);
  circle(context, 0, 0, 1 + 1.1 * px);
  context.fill();

  context.save();
  circle(context, 0, 0, 1);
  context.clip();
  drawSky(context, look);
  context.translate(0, -look.nudge);
  // Along the rim it goes around in front of the ground.
  if (look.trail < 0.5) drawSuns(context, moment);
  drawGround(context, moment, px);
  if (look.trail >= 0.5) drawSuns(context, moment);
  drawSigns(context, look);
  context.translate(0, look.nudge);
  // Darker where the ball turns away, and a gleam where it faces the light.
  const turn = context.createRadialGradient(-0.1, -0.16, 0.5, 0, 0, 1);
  turn.addColorStop(0, colour(DEEP, 0));
  turn.addColorStop(0.72, colour(DEEP, 0.08));
  turn.addColorStop(1, colour(DEEP, 0.5));
  context.fillStyle = turn;
  context.fillRect(-1, -1, 2, 2);
  context.restore();

  const rim = context.createLinearGradient(-0.4, -1, 0.35, 1);
  rim.addColorStop(0, colour([255, 255, 255], 0.95));
  rim.addColorStop(0.45, colour(LIGHT, 0.6));
  rim.addColorStop(1, colour(LIGHT, 0.38));
  context.strokeStyle = rim;
  context.lineWidth = 1.3 * px;
  circle(context, 0, 0, 1 - 0.65 * px);
  context.stroke();
}

function drawSky(context: Context, { day, horizon }: Look) {
  const sky = context.createLinearGradient(0, -1, 0, Math.min(0.9, horizon + 0.25));
  const top = mix(NIGHT.top, DAY.top, day);
  const low = mix(NIGHT.low, DAY.low, day);
  sky.addColorStop(0, colour(top));
  sky.addColorStop(0.55, colour(mix(top, low, 0.38)));
  sky.addColorStop(1, colour(low));
  context.fillStyle = sky;
  context.fillRect(-1.1, -1.1, 2.2, 2.2);
}

function drawSuns(context: Context, { look, phase }: Moment) {
  const { sunX, sunY, sunR, glow, day, follow, trail } = look;
  if (trail > 0.01) {
    // The way that it has come, fading behind it.
    const angle = Math.atan2(sunY, sunX);
    const length = 2.2;
    const way = context.createConicGradient(angle - length, 0, 0);
    way.addColorStop(0, colour(LIGHT, 0));
    way.addColorStop((0.6 * length) / (2 * Math.PI), colour(LIGHT, 0.28 * trail));
    way.addColorStop(length / (2 * Math.PI), colour(LIGHT, 0.95 * trail));
    way.addColorStop(1, colour(LIGHT, 0));
    context.strokeStyle = way;
    context.lineWidth = 0.075;
    context.lineCap = "butt";
    context.beginPath();
    context.arc(0, 0, Math.hypot(sunX, sunY), angle - length, angle);
    context.stroke();
    context.lineCap = "round";
  }
  if (sunR < 0.01) {
    shine(context, sunX, sunY, glow, LIGHT, 0.2);
    return;
  }
  shine(context, sunX, sunY, glow, LIGHT, 0.5 + 0.32 * day);
  if (follow > 0.01) {
    for (const [x, size, alpha] of [
      [look.farX, 0.5, 0.65],
      [look.nearX, 0.72, 0.85],
    ] as const) {
      const radius = sunR * size;
      context.fillStyle = colour(SUN, follow * alpha);
      circle(context, x, horizonAt(look, phase, x) - radius - 0.07, radius);
      context.fill();
    }
  }
  shine(context, sunX, sunY, sunR * 2.1, SUN, 0.75);
  context.fillStyle = colour(SUN);
  circle(context, sunX, sunY, sunR);
  context.fill();
}

function drawGround(context: Context, moment: Moment, px: number) {
  const { look } = moment;
  const { day, gap, horizon, sunX, bulge, wave } = look;
  // Broken, one half has sunk and the other one has risen.
  const halves =
    gap > 0.01
      ? ([
          [-1.05, -gap * 0.5, gap * 0.24],
          [gap * 0.5, 1.05, -gap * 0.24],
        ] as const)
      : ([[-1.05, 1.05, 0]] as const);
  const top = horizon - bulge - Math.abs(wave);
  const ground = context.createLinearGradient(0, top, 0, 1);
  ground.addColorStop(0, colour(mix(NIGHT.ground, DAY.ground, day)));
  ground.addColorStop(0.75, colour(DEEP));
  // What the sun does to the line below it.
  const middle = Math.min(0.95, Math.max(0.05, (sunX + 1) / 2));
  const line = context.createLinearGradient(-1, 0, 1, 0);
  const bright = 0.72 + 0.28 * day;
  line.addColorStop(0, colour(LIGHT, 0.3 * bright));
  line.addColorStop(middle, colour([255, 255, 255], bright));
  line.addColorStop(1, colour(LIGHT, 0.3 * bright));

  if (halves.length > 1) {
    // Nothing shines out of the crack.
    context.save();
    context.translate(0, gap * 0.42);
    context.beginPath();
    follow(context, moment, -1.05, 1.05);
    context.lineTo(1.05, 1.6);
    context.lineTo(-1.05, 1.6);
    context.fillStyle = colour(DEEP);
    context.fill();
    context.restore();
  }
  for (const [from, to, sunk] of halves) {
    context.save();
    context.translate(0, sunk);
    context.beginPath();
    follow(context, moment, from, to);
    context.lineTo(to, 1.6);
    context.lineTo(from, 1.6);
    context.closePath();
    context.fillStyle = ground;
    context.fill();
    context.beginPath();
    follow(context, moment, from, to);
    context.strokeStyle = colour(LIGHT, 0.16);
    context.lineWidth = 0.15;
    context.stroke();
    context.strokeStyle = line;
    context.lineWidth = Math.max(0.05, 1.7 * px);
    context.stroke();
    context.restore();
  }
}

/** A sign in light, with a dark edge so that it is seen on the brightest sky. */
function sign(context: Context, alpha: number, width: number, path: () => void) {
  if (alpha < 0.01) return;
  context.beginPath();
  path();
  context.strokeStyle = colour(DEEP, 0.55 * alpha);
  context.lineWidth = width + 0.09;
  context.stroke();
  context.strokeStyle = colour(SUN, alpha);
  context.lineWidth = width;
  context.stroke();
}

function drawSigns(context: Context, { question, exclamation, bars, strike }: Look) {
  // The sun is the dot of both.
  sign(context, question, 0.15, () => {
    context.arc(0, -0.34, 0.25, Math.PI * 1.03, Math.PI * 0.28);
    context.quadraticCurveTo(0, -0.06, 0, 0.1);
  });
  sign(context, exclamation, 0.17, () => {
    context.moveTo(0, -0.52);
    context.lineTo(0, -0.06);
  });
  sign(context, bars, 0.17, () => {
    context.moveTo(-0.19, -0.36);
    context.lineTo(-0.19, 0.2);
    context.moveTo(0.19, -0.36);
    context.lineTo(0.19, 0.2);
  });
  sign(context, strike, 0.1, () => {
    context.moveTo(-0.5, 0.52);
    context.lineTo(0.5, -0.32);
  });
}
