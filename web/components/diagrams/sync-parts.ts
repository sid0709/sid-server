// The picture of SyncDiagram.tsx: three panels (your Mac, the server, your Windows PC), a record in each row, and
// the sealed block that travels between them.

import { box, text, type Frame } from "./canvas";
import type { Phase } from "./SyncDiagram";

export type Sim = {
  start: number | null;
  /** How many records have set out. */
  n: number;
  /** Which version of each record the Mac has, the server holds, and the PC has opened. */
  sent: number[];
  held: number[];
  got: number[];
  tamper: boolean;
  bad: boolean;
};

const DATA: [string, string[]][] = [
  ["Bookmark", ["Miso ramen recipe", "Weeknight udon recipe", "How to proof sourdough"]],
  ["Password", ["ada@example.com · coral-river-42", "ada@example.com · quiet-maple-87", "ada@example.com · amber-field-19"]],
  ["Open tab", ["Kyoto hotels, 3–6 April", "Train times to Osaka", "Weather in Kyoto"]],
];
const PANELS = [["Your Mac", "Has the account key"], ["Sid server", "Stores sealed records. No key."], ["Your Windows PC", "Has the account key"]];
const KNOWS: [string, boolean][] = [
  ["It knows", true], ["Your email address", false], ["Your devices and their names", false], ["Which kinds: bookmarks, passwords…", false],
  ["How many records, sizes and times", false], ["It cannot read", true], ["Addresses, titles, user names,", false], ["passwords or settings", false],
];
const LENGTH = 4600;

export const syncSize = (narrow: boolean) => (narrow ? { width: 360, height: 760 } : { width: 1040, height: 430 });

/** Stable made-up ciphertext: the same seed gives the same characters. */
function hex(seed: number, groups: number) {
  let out = "";
  let v = (seed * 2654435761) >>> 0;
  for (let i = 0; i < groups; i++) {
    v = (Math.imul(v ^ (v >>> 13), 1274126177) + 12345) >>> 0;
    out += (i ? " " : "") + (v & 65535).toString(16).padStart(4, "0");
  }
  return out;
}

/** The first part `p` of a line turned into characters that keep changing. */
function mix(plain: string, p: number, seed: number, now: number) {
  const n = Math.floor(plain.length * p);
  let out = "";
  for (let i = 0; i < n; i++) out += "0123456789abcdef"[(seed + i * 7 + Math.floor(now / 70)) % 16];
  return out + plain.slice(n);
}

function key(c: CanvasRenderingContext2D, x: number, y: number) {
  c.strokeStyle = "#111111";
  c.lineWidth = 2;
  c.beginPath();
  c.arc(x, y, 7, 0, Math.PI * 2);
  c.stroke();
  c.beginPath();
  c.moveTo(x + 7, y);
  c.lineTo(x + 24, y);
  c.moveTo(x + 18, y);
  c.lineTo(x + 18, y + 6);
  c.moveTo(x + 24, y);
  c.lineTo(x + 24, y + 7);
  c.stroke();
}

export function paintSync({ c, narrow, still, now }: Frame, sim: Sim, server: boolean): Phase {
  sim.start ??= now;
  const t = still ? LENGTH * 0.93 : now - sim.start;
  const n = Math.floor(t / LENGTH);
  const u = (t % LENGTH) / LENGTH;
  const j = n % 3;
  if (n !== sim.n) {
    if (sim.n >= 0) {
      const last = sim.n % 3;
      sim.held[last] = sim.sent[last]!;
      if (!sim.bad) sim.got[last] = sim.sent[last]!;
    }
    sim.n = n;
    sim.sent[j]! += 1;
    sim.bad = sim.tamper;
    sim.tamper = false;
  }
  if (u > 0.5) sim.held[j] = sim.sent[j]!;
  if (u > 0.84 && !sim.bad) sim.got[j] = sim.sent[j]!;

  const panels = [0, 1, 2].map((i) => (narrow ? { x: 6, y: 8 + i * 252, w: 348, h: 236 } : { x: 6 + i * 364, y: 8, w: 300, h: 414 }));
  const row = (p: number, r: number) => {
    const at = panels[p]!;
    return narrow ? { x: at.x + 12, y: at.y + 66 + r * 55, w: at.w - 24, h: 48 } : { x: at.x + 14, y: at.y + 92 + r * 104, w: at.w - 28, h: 82 };
  };
  panels.forEach((p, i) => {
    box(c, p.x, p.y, p.w, p.h, i === 1 ? "#fafafa" : "#ffffff", "#d4d4d4", 16);
    text(c, PANELS[i]![0]!, p.x + 18, p.y + 32, { size: 17, weight: 600 });
    text(c, PANELS[i]![1]!, p.x + 18, p.y + 52, { size: 13, color: "#666666" });
    if (i !== 1) key(c, p.x + p.w - 46, p.y + 32);
  });

  const value = (r: number, version: number) => DATA[r]![1][version % DATA[r]![1].length]!;
  for (let r = 0; r < 3; r++) {
    const current = r === j;
    for (const side of [0, 2]) {
      const q = row(side, r);
      const sealing = side === 0 && current && u < 0.2;
      const opening = side === 2 && current && u > 0.76 && u < 0.9 && !sim.bad;
      const refused = side === 2 && current && u > 0.76 && sim.bad;
      const lit = sealing || opening || refused || (side === 0 && current && u < 0.3);
      box(c, q.x, q.y, q.w, q.h, "#ffffff", lit ? "#111111" : "#eaeaea", 10, refused ? [5, 4] : []);
      text(c, DATA[r]![0], q.x + 12, q.y + (narrow ? 18 : 28), { size: narrow ? 12 : 13, color: "#666666", weight: 500 });
      let words = value(r, (side === 0 ? sim.sent : sim.got)[r]!);
      if (sealing) words = mix(words, u / 0.2, r + 3, now);
      if (opening) words = mix(words, 1 - (u - 0.76) / 0.14, r + 9, now);
      text(c, refused ? "Does not open. Skipped." : words, q.x + 12, q.y + (narrow ? 38 : 58), { size: narrow ? 13 : 14, weight: refused ? 600 : 400, mono: sealing || opening });
    }
    if (server) continue;
    const m = row(1, r);
    box(c, m.x, m.y, m.w, m.h, "#ffffff", current && u > 0.4 && u < 0.62 ? "#111111" : "#eaeaea", 10);
    const seed = r * 101 + sim.held[r]! * 17 + 5;
    const groups = narrow ? 7 : 6;
    text(c, hex(seed, groups), m.x + 12, m.y + (narrow ? 21 : 34), { size: narrow ? 12.5 : 13.5, mono: true });
    text(c, hex(seed + 3, groups), m.x + 12, m.y + (narrow ? 39 : 58), { size: narrow ? 12.5 : 13.5, color: "#666666", mono: true });
  }

  if (server) {
    const p = panels[1]!;
    let y = p.y + (narrow ? 74 : 110);
    for (const [line, head] of KNOWS) {
      text(c, line, p.x + 18, y, { size: narrow ? 13 : 14, color: head ? "#111111" : "#444444", weight: head ? 600 : 400 });
      y += narrow ? 20 : head ? 30 : 28;
    }
  }

  if (still) return "still";
  const flight = u >= 0.2 && u < 0.46 ? { from: 0, to: 1, v: (u - 0.2) / 0.26 } : u >= 0.54 && u < 0.76 ? { from: 1, to: 2, v: (u - 0.54) / 0.22 } : null;
  if (flight && !server) {
    const a = row(flight.from, j);
    const b = row(flight.to, j);
    const e = flight.v < 0.5 ? 4 * flight.v ** 3 : 1 - (-2 * flight.v + 2) ** 3 / 2;
    const w = narrow ? 190 : 210;
    const x = a.x + (b.x - a.x) * e + 8;
    const y = a.y + (b.y - a.y) * e + (narrow ? 10 : 22);
    const spoiled = sim.bad && u >= 0.54;
    box(c, x, y, w, 34, spoiled ? "#ffffff" : "#111111", "#111111", 8, spoiled ? [5, 4] : []);
    text(c, hex(j * 101 + sim.sent[j]! * 17 + 5 + (spoiled ? 1 : 0), 5), x + w / 2, y + 22, { size: 12.5, color: spoiled ? "#111111" : "#ffffff", align: "center", mono: true });
  }
  if (sim.bad) return u < 0.54 ? "bad1" : u < 0.76 ? "bad2" : "bad3";
  return u < 0.2 ? "enc" : u < 0.54 ? "up" : u < 0.76 ? "down" : "dec";
}
