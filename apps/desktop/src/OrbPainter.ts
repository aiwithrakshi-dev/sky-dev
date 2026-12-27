import { drawOrb, SIZE } from "./drawOrb";
import { Motion } from "./motion";
import type { Pose } from "./pose";

/** A picture may come this much early: the times of a display are never exact. */
const EARLY_MS = 3;

/**
 * Keeps the canvas up to date. It draws while something moves, and does nothing
 * at all while everything stands still or nobody can see it: a window without a
 * background costs power with every picture.
 */
export class OrbPainter {
  private readonly motion = new Motion();
  private readonly context: CanvasRenderingContext2D | null;
  private readonly calm = window.matchMedia("(prefers-reduced-motion: reduce)");
  private readonly night = window.matchMedia("(prefers-color-scheme: dark)");
  private request = 0;
  private drawnAt = -Infinity;
  private rate = 0;
  private isSeen = true;
  private isReady = false;

  constructor(private readonly canvas: HTMLCanvasElement) {
    this.context = canvas.getContext("2d");
    this.motion.still = this.calm.matches;
    this.calm.addEventListener("change", this.settingChanged);
    this.night.addEventListener("change", this.settingChanged);
    // The window has moved to a display with another scale.
    window.addEventListener("resize", this.draw);
    document.addEventListener("visibilitychange", this.draw);
  }

  end() {
    cancelAnimationFrame(this.request);
    this.request = 0;
    this.isReady = false;
    this.calm.removeEventListener("change", this.settingChanged);
    this.night.removeEventListener("change", this.settingChanged);
    window.removeEventListener("resize", this.draw);
    document.removeEventListener("visibilitychange", this.draw);
  }

  /** Nothing is drawn before the first of these. */
  show(pose: Pose, struck: boolean, key: string) {
    this.isReady = true;
    this.motion.show(pose, struck, key, performance.now());
    this.draw();
  }

  resize(big: boolean, ms: number) {
    this.motion.resize(big, ms, performance.now());
    this.draw();
  }

  hear(level: number) {
    if (this.motion.hear(level)) this.draw();
  }

  say(level: number) {
    if (this.motion.say(level, performance.now())) this.draw();
  }

  /** Whether the window can be seen. A hidden one may go on drawing. */
  seen(isSeen: boolean) {
    this.isSeen = isSeen;
    this.draw();
  }

  private readonly settingChanged = () => {
    this.motion.still = this.calm.matches;
    this.draw();
  };

  /** Asks for a picture, unless one is on its way. */
  private readonly draw = () => {
    if (!this.isReady || !this.isSeen || document.hidden) return;
    // Something has changed, so it is due with the next picture of the display.
    this.rate = 60;
    this.request ||= requestAnimationFrame(this.tick);
  };

  private readonly tick = (now: number) => {
    this.request = 0;
    if (!this.isSeen || document.hidden) return;
    if (now - this.drawnAt >= 1000 / this.rate - EARLY_MS) {
      this.drawnAt = now;
      const moment = this.motion.at(now);
      this.rate = moment.rate;
      this.paint(moment);
    }
    if (this.rate > 0) this.request = requestAnimationFrame(this.tick);
  };

  private paint(moment: Parameters<typeof drawOrb>[1]) {
    if (!this.context) return;
    const scale = window.devicePixelRatio;
    const pixels = Math.round(SIZE * scale);
    if (this.canvas.width !== pixels) {
      this.canvas.width = pixels;
      this.canvas.height = pixels;
    }
    drawOrb(this.context, moment, scale, !this.night.matches);
  }
}
