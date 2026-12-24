// The picture of KeysDiagram.tsx: boxes for each key, the arrows between them, and the ones the current step lights.

import { box, text } from "./canvas";

type Rect = [number, number, number, number];
type Id = "P" | "A" | "M" | "S" | "R" | "SV" | "L" | "K" | "SS";

const WIDE: Record<Id, Rect> = {
  P: [10, 62, 170, 76], A: [224, 40, 180, 120], M: [448, 62, 150, 76], S: [662, 30, 164, 70], R: [662, 138, 164, 70],
  SV: [876, 30, 156, 70], L: [662, 270, 164, 70], K: [448, 270, 164, 70], SS: [876, 270, 156, 70],
};
const NARROW: Record<Id, Rect> = {
  P: [20, 8, 320, 60], A: [20, 92, 320, 96], M: [20, 212, 320, 56], S: [8, 300, 164, 66], R: [188, 300, 164, 66],
  SV: [8, 404, 164, 66], L: [188, 404, 164, 66], K: [188, 508, 164, 66], SS: [8, 508, 164, 66],
};
const WORDS: Record<Id, [string, string]> = {
  P: ["Your password", "••••••••••••"], A: ["Argon2id", "64 MB · 3 passes"], M: ["Master key", "never sent"],
  S: ["Sign-in key", "sent over TLS"], R: ["Wrapping key", "stays here"], SV: ["Server", "keeps a hash of it"],
  L: ["Locked account key", "safe to store"], K: ["Account key", "random, encrypts data"], SS: ["Server", "cannot open it"],
};
const EDGES: [Id, Id][] = [["P", "A"], ["A", "M"], ["M", "S"], ["M", "R"], ["S", "SV"], ["R", "L"], ["K", "L"], ["L", "SS"]];
const LIT: Id[][] = [["P", "A", "M"], ["M", "S", "R"], ["S", "SV"], ["R", "K", "L", "SS"]];
const HOT = [["P>A", "A>M"], ["M>S", "M>R"], ["S>SV"], ["R>L", "K>L", "L>SS"]];

export const keysSize = (narrow: boolean) => (narrow ? { width: 360, height: 590 } : { width: 1040, height: 370 });

/** Where the line between two boxes' middles leaves the first. */
function rim([x, y, w, h]: Rect, dx: number, dy: number): [number, number] {
  const s = Math.min(dx ? w / 2 / Math.abs(dx) : 1e9, dy ? h / 2 / Math.abs(dy) : 1e9);
  return [x + w / 2 + dx * s, y + h / 2 + dy * s];
}

export function paintKeys(c: CanvasRenderingContext2D, narrow: boolean, still: boolean, t: number, step: number) {
  const at = narrow ? NARROW : WIDE;
  if (!narrow) {
    c.setLineDash([4, 5]);
    c.strokeStyle = "#d4d4d4";
    c.lineWidth = 1.25;
    c.beginPath();
    c.moveTo(851, 6);
    c.lineTo(851, 362);
    c.stroke();
    c.setLineDash([]);
    text(c, "On your device", 841, 364, { size: 12.5, color: "#666666", weight: 500, align: "right" });
    text(c, "On the server", 861, 364, { size: 12.5, color: "#666666", weight: 500 });
  }
  for (const [from, to] of EDGES) {
    const a = at[from];
    const b = at[to];
    const dx = b[0] + b[2] / 2 - (a[0] + a[2] / 2);
    const dy = b[1] + b[3] / 2 - (a[1] + a[3] / 2);
    const [px, py] = rim(a, dx, dy);
    const [qx, qy] = rim(b, -dx, -dy);
    const lit = HOT[step]!.includes(`${from}>${to}`);
    c.strokeStyle = c.fillStyle = lit ? "#111111" : "#d4d4d4";
    c.lineWidth = lit ? 2 : 1.25;
    c.beginPath();
    c.moveTo(px, py);
    c.lineTo(qx, qy);
    c.stroke();
    const angle = Math.atan2(qy - py, qx - px);
    c.beginPath();
    c.moveTo(qx, qy);
    c.lineTo(qx - 9 * Math.cos(angle - 0.45), qy - 9 * Math.sin(angle - 0.45));
    c.lineTo(qx - 9 * Math.cos(angle + 0.45), qy - 9 * Math.sin(angle + 0.45));
    c.fill();
    if (!lit || still) continue;
    for (let i = 0; i < 3; i++) {
      const v = (t / 1100 + i / 3) % 1;
      c.beginPath();
      c.arc(px + (qx - px) * v, py + (qy - py) * v, 3.5, 0, Math.PI * 2);
      c.fill();
    }
  }
  for (const id of Object.keys(at) as Id[]) {
    const [x, y, w, h] = at[id];
    const lit = LIT[step]!.includes(id);
    const dark = id === "K";
    box(c, x, y, w, h, dark ? "#111111" : id === "SV" || id === "SS" ? "#fafafa" : "#ffffff", lit ? "#111111" : "#d4d4d4", 12);
    if (lit) box(c, x - 4, y - 4, w + 8, h + 8, null, "#111111", 15);
    const mx = x + w / 2;
    const top = id === "A" ? y + 26 : y + h / 2 - 4;
    text(c, WORDS[id][0], mx, top, { size: 14.5, color: dark ? "#ffffff" : "#111111", weight: 600, align: "center" });
    text(c, WORDS[id][1], mx, top + (id === "A" ? h - 38 : 20), { size: 12.5, color: dark ? "#dddddd" : "#666666", align: "center", mono: id === "P" });
    if (id !== "A") continue;
    // Argon2id's memory, filling and churning.
    const cols = narrow ? 24 : 14;
    const x0 = mx - (cols * 8) / 2;
    const beat = Math.floor(t / 90);
    for (let row = 0; row < 4; row++) {
      for (let col = 0; col < cols; col++) {
        c.fillStyle = lit && (col * 31 + row * 17 + beat * 13) % 11 < 4 ? "#111111" : "#eaeaea";
        c.fillRect(x0 + col * 8, y + 36 + row * 8, 6, 6);
      }
    }
  }
}
