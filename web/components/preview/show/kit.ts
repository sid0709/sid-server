// The director's tools for the agent show: Sid's own blue cursor and the person's pointer, moved over the stage the way
// the ad recordings move them (sid-ads, the "scene cuts"): the cursor travels first, on a slight curve, and only then
// does the click or the typing happen. Every wait can be paused (the show is off screen) and stopped (another chapter
// was picked), so a chapter is a plain async function that reads from top to bottom.

/** The width the stage is laid out at; FitToWidth scales the finished picture. */
export const STAGE_W = 1440;
export const STAGE_H = 900;

export type Point = { x: number; y: number };
/** Where on an element the cursor lands: its middle, a side, or a fraction of its box. */
export type At = "center" | "left" | "right" | "below" | { fx?: number; fy?: number; y?: number };

/** Thrown out of every wait once the chapter is no longer wanted. */
export class Stopped extends Error {
  constructor() {
    super("stopped");
  }
}

/** `fast`: the visitor asked for less motion, so every beat lands at once and nothing travels. */
export type Control = { stopped: boolean; paused: boolean; fast: boolean };

type Nodes = {
  root: () => HTMLElement | null;
  sid: () => HTMLElement | null;
  label: () => HTMLElement | null;
  ripple: () => HTMLElement | null;
  you: () => HTMLElement | null;
};

export type Cursor = {
  show(at?: Point): void;
  hide(): void;
  to(target: HTMLElement | Point | null, at?: At, ms?: number): Promise<void>;
  click(): Promise<void>;
};

export type Kit = {
  wait(ms: number): Promise<void>;
  /** The element marked `data-hot="name"`, once it is drawn (or null after a short wait). */
  hot(name: string, ms?: number): Promise<HTMLElement | null>;
  sid: Cursor & {
    say(text: string): void;
    /** Moves along a line of text, as if reading or selecting it. */
    glide(el: HTMLElement | null, ms?: number): Promise<void>;
  };
  you: Cursor;
  /** Types `text` a few letters at a time into whatever `put` draws. */
  type(text: string, put: (shown: string) => void): Promise<void>;
  /** The corner the person's pointer rests in while Sid works. */
  park(): Promise<void>;
};

const sleep = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

export function makeKit(control: Control, nodes: Nodes): Kit {
  const check = () => {
    if (control.stopped || !nodes.root()?.isConnected) throw new Stopped();
  };

  const wait = async (ms: number) => {
    if (control.fast) {
      // Still a turn of the event loop, so React draws what the last beat changed before the next one looks for it.
      await sleep(0);
      check();
      return;
    }
    let left = ms;
    while (left > 0) {
      check();
      const step = Math.min(left, 40);
      await sleep(step);
      if (!control.paused) left -= step;
    }
    check();
  };

  /** Stage pixels: the stage is scaled to the screen, the cursors live inside it at full size. */
  const scale = () => {
    const root = nodes.root();
    return root ? root.getBoundingClientRect().width / STAGE_W || 1 : 1;
  };

  const point = (el: HTMLElement, at: At = "center"): Point => {
    const root = nodes.root();
    if (!root) return { x: 0, y: 0 };
    const k = scale();
    const r = el.getBoundingClientRect();
    const o = root.getBoundingClientRect();
    const left = (r.left - o.left) / k;
    const top = (r.top - o.top) / k;
    const w = r.width / k;
    const h = r.height / k;
    if (at === "left") return { x: left + 12, y: top + h / 2 };
    if (at === "right") return { x: left + w - 16, y: top + h / 2 };
    if (at === "below") return { x: left + 10, y: top + h + 14 };
    if (typeof at === "object") return { x: left + w * (at.fx ?? 0.5), y: top + (at.y ?? h * (at.fy ?? 0.5)) };
    return { x: left + w / 2, y: top + h / 2 };
  };

  const hot = async (name: string, ms = 1200) => {
    const end = Date.now() + ms;
    for (;;) {
      check();
      const el = nodes.root()?.querySelector<HTMLElement>(`[data-hot="${name}"]`);
      if (el && el.getBoundingClientRect().width > 1) return el;
      if (Date.now() > end) return null;
      await wait(40);
    }
  };

  /** Moves `node` from one point to another on a gentle curve, as a hand does, and leaves it there. */
  const arc = async (node: HTMLElement | null, from: Point, to: Point, ms: number) => {
    if (!node) return;
    const put = (p: Point) => (node.style.transform = `translate3d(${p.x.toFixed(1)}px, ${p.y.toFixed(1)}px, 0)`);
    if (control.fast || Math.hypot(to.x - from.x, to.y - from.y) < 2 || typeof node.animate !== "function") {
      put(to);
      return;
    }
    const mx = (from.x + to.x) / 2 + (to.y - from.y) * 0.12;
    const my = (from.y + to.y) / 2 - (to.x - from.x) * 0.08;
    const frames: Keyframe[] = [];
    for (let i = 0; i <= 16; i++) {
      const t = i / 16;
      const u = 1 - t;
      const x = u * u * from.x + 2 * u * t * mx + t * t * to.x;
      const y = u * u * from.y + 2 * u * t * my + t * t * to.y;
      frames.push({ transform: `translate3d(${x.toFixed(1)}px, ${y.toFixed(1)}px, 0)` });
    }
    const motion = node.animate(frames, { duration: ms, easing: "cubic-bezier(.45,0,.2,1)", fill: "forwards" });
    await new Promise<void>((done) => {
      motion.onfinish = () => done();
      motion.oncancel = () => done();
      setTimeout(done, ms + 80);
    });
    put(to);
    motion.cancel();
    check();
  };

  const cursor = (node: () => HTMLElement | null, home: Point, pace: number): Cursor & { at: () => Point } => {
    let at = { ...home };
    const place = (p: Point) => {
      at = p;
      const n = node();
      if (n) n.style.transform = `translate3d(${p.x}px, ${p.y}px, 0)`;
    };
    return {
      at: () => at,
      show(p) {
        if (p) place(p);
        const n = node();
        if (n) n.style.opacity = "1";
      },
      hide() {
        const n = node();
        if (n) n.style.opacity = "0";
      },
      async to(target, where, ms) {
        check();
        if (!target) return;
        const end = target instanceof HTMLElement ? point(target, where) : target;
        const n = node();
        if (n && n.style.opacity !== "1") {
          // Sid's cursor comes in from just beside where it is going, never from a far corner.
          place({ x: Math.min(STAGE_W - 80, end.x + 110), y: end.y + 80 });
          n.style.opacity = "1";
        }
        const dur = ms ?? Math.max(240, Math.min(560, 180 + Math.hypot(end.x - at.x, end.y - at.y) * pace));
        await arc(n, at, end, dur);
        at = end;
      },
      async click() {
        check();
        const arrow = node()?.querySelector("svg");
        arrow?.animate?.([{ transform: "scale(1)" }, { transform: "scale(.84)" }, { transform: "scale(1)" }], { duration: 200 });
        await wait(110);
      },
    };
  };

  const sidCursor = cursor(nodes.sid, { x: 900, y: 420 }, 0.32);
  const youCursor = cursor(nodes.you, { x: STAGE_W - 70, y: STAGE_H - 70 }, 0.4);

  const sid: Kit["sid"] = {
    ...sidCursor,
    async click() {
      const p = sidCursor.at();
      nodes.ripple()?.animate?.(
        [
          { transform: `translate3d(${p.x}px, ${p.y}px, 0) scale(.3)`, opacity: 0.9 },
          { transform: `translate3d(${p.x}px, ${p.y}px, 0) scale(1.4)`, opacity: 0 },
        ],
        { duration: 420, easing: "ease-out" },
      );
      await sidCursor.click();
    },
    say(text) {
      const label = nodes.label();
      if (label) label.textContent = text;
    },
    async glide(el, ms = 520) {
      if (!el) return;
      const start = point(el, "left");
      const end = point(el, "right");
      await sidCursor.to(start, undefined, 260);
      await sidCursor.to(end, undefined, ms);
    },
  };

  const you: Cursor = {
    ...youCursor,
    async click() {
      const n = nodes.you()?.firstElementChild as HTMLElement | null;
      n?.animate?.([{ transform: "scale(1)" }, { transform: "scale(.86)" }, { transform: "scale(1)" }], { duration: 200 });
      await wait(200);
    },
  };

  const type = async (text: string, put: (shown: string) => void) => {
    const letters = Array.from(text);
    if (control.fast) {
      put(text);
      return;
    }
    let n = 0;
    while (n < letters.length) {
      n = Math.min(letters.length, n + 2 + Math.round(Math.random() * 2));
      put(letters.slice(0, n).join(""));
      await wait(22);
    }
  };

  const park = async () => {
    youCursor.show();
    await youCursor.to({ x: STAGE_W - 64, y: STAGE_H - 60 }, undefined, 480);
  };

  return { wait, hot, sid, you, type, park };
}
