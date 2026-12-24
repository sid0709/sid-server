// The director's tools: Sid's pointer and the visitor's stand-in, moved over the window on a gentle curve with
// easing; hover and press on what they reach; and typing a character at a time. Every wait holds while the window is
// off screen or paused, and stops when another errand starts.

/** The size the window is laid out at; the component scales the finished picture. */
export const STAGE_W = 1440;
export const STAGE_H = 900;

export type Point = { x: number; y: number };
/** Where on an element the pointer lands: its middle, a side, or a fraction of its box. */
export type At = "center" | "left" | "right" | { fx?: number; fy?: number };

/** Thrown out of every wait once the errand is no longer wanted. */
export class Stopped extends Error {
  constructor() {
    super("stopped");
  }
}

/** `fast`: the visitor asked for less motion, so every beat lands at once and nothing travels. */
export type Control = { stopped: boolean; paused: boolean; fast: boolean; pace?: number; answer?: (allow: boolean) => void };

type Nodes = { root: () => HTMLElement | null; sid: () => HTMLElement | null; you: () => HTMLElement | null };

export type Cursor = {
  hide(): void;
  to(target: HTMLElement | null, at?: At, ms?: number): Promise<void>;
  click(): Promise<void>;
};

export type Kit = {
  fast: boolean;
  wait(ms: number): Promise<void>;
  /** The element marked `data-hot="name"`, once it is drawn (or null after a short wait). */
  hot(name: string, ms?: number): Promise<HTMLElement | null>;
  sid: Cursor & {
    /** Moves along a line of text, as if reading it. */
    glide(el: HTMLElement | null, ms?: number): Promise<void>;
  };
  you: Cursor;
  /** Types `text` a character at a time into whatever `put` draws. */
  type(text: string, put: (shown: string) => void, pace?: number): Promise<void>;
};

const sleep = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

export function makeKit(control: Control, nodes: Nodes): Kit {
  const check = () => {
    if (control.stopped || !nodes.root()?.isConnected) throw new Stopped();
  };

  const wait = async (ms: number) => {
    if (control.fast) {
      // Still a turn of the event loop, so React draws the last beat before the next one looks for it.
      await sleep(0);
      check();
      return;
    }
    let left = ms * (control.pace ?? 1);
    while (left > 0 || control.paused) {
      check();
      const step = control.paused ? 120 : Math.min(left, 40);
      await sleep(step);
      if (!control.paused) left -= step;
    }
    check();
  };

  const point = (el: HTMLElement, at: At = "center"): Point => {
    const root = nodes.root();
    if (!root) return { x: 0, y: 0 };
    const o = root.getBoundingClientRect();
    const k = o.width / STAGE_W || 1;
    const r = el.getBoundingClientRect();
    const left = (r.left - o.left) / k;
    const top = (r.top - o.top) / k;
    const w = r.width / k;
    const h = r.height / k;
    if (at === "left") return { x: left + 12, y: top + h / 2 };
    if (at === "right") return { x: left + w - 14, y: top + h / 2 };
    if (at === "center") return { x: left + w / 2, y: top + h / 2 };
    return { x: left + w * (at.fx ?? 0.5), y: top + h * (at.fy ?? 0.5) };
  };

  const hot = async (name: string, ms = 1500) => {
    const end = Date.now() + ms;
    for (;;) {
      check();
      const el = nodes.root()?.querySelector<HTMLElement>(`[data-hot="${name}"]`);
      if (el && el.getBoundingClientRect().width > 1) return el;
      if (Date.now() > end) return null;
      await wait(40);
    }
  };

  const put = (node: HTMLElement, p: Point) => {
    node.style.transform = `translate3d(${p.x.toFixed(1)}px, ${p.y.toFixed(1)}px, 0)`;
  };

  /** A hand's path: a shallow curve, quick in the middle and slow as it arrives. */
  const arc = async (node: HTMLElement, from: Point, to: Point, ms: number) => {
    if (control.fast || Math.hypot(to.x - from.x, to.y - from.y) < 2 || typeof node.animate !== "function") {
      put(node, to);
      return;
    }
    const mx = (from.x + to.x) / 2 + (to.y - from.y) * 0.12;
    const my = (from.y + to.y) / 2 - (to.x - from.x) * 0.08;
    const frames: Keyframe[] = [];
    for (let i = 0; i <= 20; i++) {
      const t = i / 20;
      const u = 1 - t;
      const x = u * u * from.x + 2 * u * t * mx + t * t * to.x;
      const y = u * u * from.y + 2 * u * t * my + t * t * to.y;
      frames.push({ transform: `translate3d(${x.toFixed(1)}px, ${y.toFixed(1)}px, 0)` });
    }
    const motion = node.animate(frames, { duration: ms, easing: "cubic-bezier(.45,.05,.15,1)", fill: "forwards" });
    let done = false;
    motion.onfinish = () => (done = true);
    motion.oncancel = () => (done = true);
    for (let waited = 0; !done && waited < ms + 120; waited += 30) await sleep(30);
    put(node, to);
    motion.cancel();
    check();
  };

  let over: HTMLElement | null = null;
  const leave = () => {
    over?.removeAttribute("data-over");
    over = null;
  };

  const cursor = (node: () => HTMLElement | null, home: Point, pace: number) => {
    let at = { ...home };
    let target: HTMLElement | null = null;
    return {
      at: () => at,
      hide() {
        const n = node();
        if (n) n.style.opacity = "0";
        leave();
      },
      async to(el: HTMLElement | null, where?: At, ms?: number) {
        check();
        const n = node();
        if (!el || !n || control.fast) {
          target = el;
          return;
        }
        const end = point(el, where);
        if (n.style.opacity !== "1") {
          at = { x: Math.min(STAGE_W - 60, end.x + 140), y: Math.min(STAGE_H - 40, end.y + 110) };
          put(n, at);
          n.style.opacity = "1";
        }
        leave();
        const dur = ms ?? Math.max(300, Math.min(760, 240 + Math.hypot(end.x - at.x, end.y - at.y) * pace));
        await arc(n, at, end, dur);
        at = end;
        target = el;
        over = el;
        el.setAttribute("data-over", "");
        await wait(90);
      },
      async click() {
        check();
        if (control.fast) return;
        const arrow = node()?.querySelector("svg");
        arrow?.animate?.([{ transform: "scale(1)" }, { transform: "scale(.82)" }, { transform: "scale(1)" }], { duration: 190 });
        node()?.querySelector<HTMLElement>(".sw-ripple")?.animate?.(
          [
            { transform: "scale(.3)", opacity: 0.9 },
            { transform: "scale(1.3)", opacity: 0 },
          ],
          { duration: 420, easing: "ease-out" },
        );
        const pressed = target;
        pressed?.setAttribute("data-press", "");
        await wait(130);
        pressed?.removeAttribute("data-press");
        await wait(90);
      },
    };
  };

  const sidCursor = cursor(nodes.sid, { x: 700, y: 500 }, 0.55);
  const youCursor = cursor(nodes.you, { x: STAGE_W - 90, y: STAGE_H - 90 }, 0.6);

  const sid: Kit["sid"] = {
    ...sidCursor,
    async glide(el, ms = 700) {
      if (!el) return;
      await sidCursor.to(el, { fx: 0.02, fy: 0.5 }, 320);
      el.removeAttribute("data-over");
      await sidCursor.to(el, { fx: 0.96, fy: 0.6 }, ms);
    },
  };

  const type = async (text: string, draw: (shown: string) => void, pace = 34) => {
    if (control.fast) {
      draw(text);
      return;
    }
    const letters = Array.from(text);
    for (let n = 1; n <= letters.length; n++) {
      draw(letters.slice(0, n).join(""));
      const c = letters[n - 1];
      await wait(pace * (c === " " ? 1.5 : c === "," || c === "." ? 3 : 0.6 + Math.random() * 0.8));
    }
  };

  return { fast: control.fast, wait, hot, sid, you: youCursor, type };
}
