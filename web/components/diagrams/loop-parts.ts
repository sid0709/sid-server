// The two halves of the agent loop picture (AgentLoop.tsx) at time t: the booking page, and Sid's record beside it.

import { box, text } from "./canvas";

type Rect = { x: number; y: number; w: number; h: number };
type C = CanvasRenderingContext2D;

export function pointer(c: C, x: number, y: number, mine: boolean, label: string) {
  c.beginPath();
  [[0, 0], [0, 20], [5, 15.5], [9, 23], [12.5, 21.5], [8.5, 14], [15, 14]].forEach(([dx, dy], i) => (i ? c.lineTo(x + dx!, y + dy!) : c.moveTo(x, y)));
  c.closePath();
  c.fillStyle = mine ? "#ffffff" : "#111111";
  c.fill();
  c.strokeStyle = "#111111";
  c.lineWidth = 1.5;
  c.stroke();
  box(c, x + 14, y + 20, label.length * 8 + 14, 20, mine ? "#ffffff" : "#111111", "#111111", 6);
  text(c, label, x + 21, y + 34, { size: 12, color: mine ? "#111111" : "#ffffff", weight: 600 });
}

const FIELDS = [["Date", "Thu, Jan 7"], ["Time", "19:00"], ["Guests", "2"], ["Name", "Ada Park"]] as const;

export function paintPage(c: C, page: Rect, narrow: boolean, t: number) {
  box(c, page.x, page.y, page.w, page.h, "#ffffff", "#d4d4d4", 14);
  c.fillStyle = "#dddddd";
  for (let i = 0; i < 3; i++) {
    c.beginPath();
    c.arc(page.x + 18 + i * 15, page.y + 20, 5, 0, Math.PI * 2);
    c.fill();
  }
  box(c, page.x + 72, page.y + 9, page.w - 90, 23, "#f5f5f5", null, 6);
  text(c, "tables.example/reserve", page.x + 84, page.y + 25, { size: 12, color: "#666666" });
  c.strokeStyle = "#eaeaea";
  c.beginPath();
  c.moveTo(page.x, page.y + 40);
  c.lineTo(page.x + page.w, page.y + 40);
  c.stroke();

  const width = narrow ? 156 : 280;
  const xs = [page.x + (narrow ? 12 : 26), page.x + (narrow ? 184 : 334)];
  const ys = [page.y + (narrow ? 118 : 138), page.y + (narrow ? 190 : 226)];
  const fields = FIELDS.map(([label, value], i) => ({ label, value, x: xs[i % 2]!, y: ys[i >> 1]! }));
  const button = { x: xs[0]!, y: page.y + (narrow ? 258 : 306), w: narrow ? 140 : 170, h: 42 };
  const done = t > 11800;

  text(c, done ? "You are booked" : "Reserve a table", xs[0]!, page.y + (narrow ? 72 : 82), { size: narrow ? 19 : 24, weight: 700 });
  text(c, done ? "Table for 2, Thursday, January 7 at 19:00" : "Noodle House · 14 Pine Street", xs[0]!, page.y + (narrow ? 92 : 106), { size: narrow ? 12.5 : 14, color: "#666666" });
  fields.forEach((f, i) => {
    const from = 2800 + i * 950;
    const typed = Math.max(0, Math.min(1, (t - from - 520) / 360));
    text(c, f.label, f.x, f.y - 7, { size: 12.5, color: "#666666", weight: 500 });
    box(c, f.x, f.y, width, 40, "#ffffff", t > from + 450 && t < from + 950 ? "#111111" : "#d4d4d4", 8);
    text(c, f.value.slice(0, Math.round(f.value.length * typed)), f.x + 12, f.y + 25, { size: 14 });
    if (t > 6600 + i * 200 && !done) text(c, "✓", f.x + width - 14, f.y + 26, { size: 15, weight: 700, align: "right" });
  });
  box(c, button.x, button.y, button.w, button.h, done ? "#f5f5f5" : "#111111", null, 9);
  text(c, done ? "Reserved" : "Reserve", button.x + button.w / 2, button.y + 26, { size: 14, color: done ? "#666666" : "#ffffff", weight: 600, align: "center" });

  // Looking: a line sweeps down, and every control it passes gets a number.
  const sweep = page.y + 40 + (page.h - 40) * Math.min(1, t / 1500);
  if (t < 1500) {
    c.fillStyle = "rgba(17,17,17,0.06)";
    c.fillRect(page.x + 1, page.y + 41, page.w - 2, sweep - page.y - 41);
    c.fillStyle = "#111111";
    c.fillRect(page.x + 1, sweep, page.w - 2, 1.5);
  }
  if (t < 6600) {
    const marks = [...fields.map((f) => [f.x + width - 8, f.y - 6]), [button.x + button.w, button.y]];
    marks.forEach(([x, y], i) => {
      if (t < 1500 && y! > sweep) return;
      box(c, x! - 11, y! - 9, 22, 19, "#111111", null, 5);
      text(c, String(i + 1), x!, y! + 5, { size: 12, color: "#ffffff", weight: 700, align: "center" });
    });
  }
  return { fields, button };
}

const LOG: [number, string, string][] = [
  [200, "Look", "5 controls on the page"],
  [1900, "Decide", "fill four fields, then reserve"],
  [2900, "Act", "typed Thu, Jan 7"],
  [3850, "Act", "typed 19:00, 2, Ada Park"],
  [6700, "Check", "all four read back"],
  [7700, "Ask", "this books a table in your name"],
  [10700, "Act", "pressed Reserve"],
  [11900, "Check", "booking confirmed"],
];

/** Returns where "Allow" is, for the visitor's pointer to go to. */
export function paintSide(c: C, side: Rect, narrow: boolean, t: number) {
  box(c, side.x, side.y, side.w, side.h, "#fafafa", "#d4d4d4", 14);
  text(c, "Sid", side.x + 18, side.y + 30, { size: 16, weight: 700 });
  box(c, side.x + side.w - 92, side.y + 13, 76, 24, "#ffffff", "#d4d4d4", 12);
  text(c, "Ask first", side.x + side.w - 54, side.y + 29, { size: 12, weight: 600, align: "center" });

  const line = narrow ? 24 : 30;
  const top = side.y + (narrow ? 58 : 68);
  let y = top;
  for (const [from, verb, what] of LOG) {
    if (t < from) continue;
    text(c, verb, side.x + 18, y, { size: 13, weight: 600 });
    text(c, what, side.x + 78, y, { size: 13, color: "#444444" });
    y += line;
    if (verb !== "Ask" || t >= 10500) continue;
    const w = side.w - 36;
    const x = side.x + 18;
    const cy = y - 8;
    box(c, x, cy, w, narrow ? 68 : 92, "#ffffff", "#111111", 12);
    text(c, "Reserve this table?", x + 14, cy + 24, { size: 14, weight: 600 });
    if (!narrow) text(c, "Thu, Jan 7 · 19:00 · 2 guests", x + 14, cy + 43, { size: 12.5, color: "#666666" });
    const by = cy + (narrow ? 34 : 54);
    box(c, x + 14, by, 90, 28, t > 9900 ? "#444444" : "#111111", null, 8);
    text(c, "Allow", x + 59, by + 19, { size: 13, color: "#ffffff", weight: 600, align: "center" });
    box(c, x + 112, by, 90, 28, "#ffffff", "#d4d4d4", 8);
    text(c, "Not now", x + 157, by + 19, { size: 13, weight: 600, align: "center" });
    y += narrow ? 72 : 98;
  }
  return { x: side.x + 70, y: top + 6 * line + (narrow ? 34 : 52) };
}
