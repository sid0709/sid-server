"use client";

// The agent's loop on a made-up booking page: number the controls, decide, type, check, ask, click, confirm.

import { useRef, useState } from "react";
import { ease, useCanvas, type Frame } from "./canvas";
import Diagram from "./Diagram";
import { paintPage, paintSide, pointer } from "./loop-parts";

const LENGTH = 14600;
const STAGES = ["Look", "Decide", "Ask", "Act", "Check"];
/** Where each stage's button starts the loop, and the picture it holds for a visitor who asked for less motion. */
const STARTS = [0, 1800, 7600, 2800, 6600];
const STILLS = [800, 2000, 8600, 5000, 7200];
const NOTES = [
  "Look: Sid takes a picture of the page and a numbered map of everything that can be clicked or typed into.",
  "Decide: the model you chose plans the next actions against those numbers.",
  "Ask: a click that commits you waits for your yes. Sid does not press it for you.",
  "Act: Sid types and clicks as real input, in your own tab, where you can watch.",
  "Check: what was typed is read back, and the result is confirmed before Sid says it is done.",
];
const stageAt = (t: number) => (t < 1500 ? 0 : t < 2800 ? 1 : t < 6600 ? 3 : t < 7700 ? 4 : t < 10500 ? 2 : t < 11700 ? 3 : 4);

export default function AgentLoop() {
  const [at, setAt] = useState(0);
  const start = useRef<number | null>(null);
  const held = useRef(8600);

  const draw = ({ c, narrow, still, now }: Frame) => {
    start.current ??= now;
    const t = still ? held.current : (now - start.current) % LENGTH;
    const page = narrow ? { x: 4, y: 4, w: 352, h: 356 } : { x: 6, y: 8, w: 640, h: 424 };
    const side = narrow ? { x: 4, y: 372, w: 352, h: 284 } : { x: 668, y: 8, w: 366, h: 424 };
    const { fields, button } = paintPage(c, page, narrow, t);
    const allow = paintSide(c, side, narrow, t);

    let p = { x: page.x + page.w - 90, y: page.y + 60 };
    const toward = (to: { x: number; y: number }, v: number) => {
      p = { x: p.x + (to.x - p.x) * v, y: p.y + (to.y - p.y) * v };
    };
    fields.forEach((field, i) => {
      const from = 2800 + i * 950;
      if (t > from) toward({ x: field.x + 70, y: field.y + 18 }, ease((t - from) / 460));
    });
    if (t > 10500) toward({ x: button.x + 90, y: button.y + 18 }, ease((t - 10500) / 600));
    if (t > 11100 && t < 11600) {
      c.strokeStyle = "#111111";
      c.lineWidth = 2;
      c.beginPath();
      c.arc(p.x, p.y, 6 + (t - 11100) / 18, 0, Math.PI * 2);
      c.stroke();
    }
    if (t > 1500 && !still) pointer(c, p.x, p.y, false, "Sid");
    if (t > 8300 && t < 10500) {
      const v = ease((t - 8300) / 1400);
      const from = { x: side.x + side.w - 60, y: side.y + side.h - 50 };
      pointer(c, from.x + (allow.x - from.x) * v, from.y + (allow.y - from.y) * v, true, "You");
    }
    const stage = stageAt(t);
    if (!still && stage !== at) setAt(stage);
  };

  const { ref, redraw } = useCanvas((narrow) => (narrow ? { width: 360, height: 660 } : { width: 1040, height: 440 }), draw);

  return (
    <Diagram
      canvas={ref}
      label="Animation: Sid numbers the controls on a booking page, fills the form, checks it, asks before reserving, then confirms the result."
      buttons={STAGES.map((stage, i) => ({
        text: stage,
        on: at === i,
        pick: () => {
          start.current = performance.now() - STARTS[i]!;
          held.current = STILLS[i]!;
          setAt(i);
          requestAnimationFrame(redraw);
        },
      }))}
      note={NOTES[at]!}
    />
  );
}
