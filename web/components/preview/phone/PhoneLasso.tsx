"use client";

import { type PointerEvent, type RefObject, useEffect, useRef, useState } from "react";
import { SidMark } from "../icons";

// Sid's lasso on iPhone (Sid/SidLasso.swift): the screen dims, a finger draws a ring round what to ask about, and a frame
// closes round the page text inside it, with Explain, 3-line summary, Ask and Redo. A short stroke is a tap that picks
// the smallest block under it. With `demo` the ring draws itself once, so the section that shows it explains itself.

type Point = { x: number; y: number };
type Box = { x: number; y: number; w: number; h: number };

type Props = {
  page: RefObject<HTMLElement | null>;
  demo?: boolean;
  onCancel: () => void;
  onExplain: (text: string) => void;
  onSummary: (text: string) => void;
  onAsk: (text: string) => void;
};

/** The phone's screen in points, and the room the status bar keeps above (`windowInsets().top`). */
const W = 402;
const H = 874;
const TOP = 62;
const BLOCKS = "h1, h2, h3, h4, p, li, td, th, label, blockquote, figcaption";

const HINT = "Draw a circle around what you want to ask about";

export default function PhoneLasso({ page, demo, onCancel, onExplain, onSummary, onAsk }: Props) {
  const layer = useRef<HTMLDivElement>(null);
  const [points, setPoints] = useState<Point[]>([]);
  const [box, setBox] = useState<Box | null>(null);
  const [text, setText] = useState("");
  const [message, setMessage] = useState(HINT);
  const [framed, setFramed] = useState(false);
  const drawing = useRef(false);

  /** A point of the page, in the screen's points (the preview is scaled to fit). */
  const local = (clientX: number, clientY: number): Point => {
    const rect = layer.current!.getBoundingClientRect();
    const scale = W / rect.width;
    return { x: (clientX - rect.left) * scale, y: (clientY - rect.top) * scale };
  };

  const blocks = () => {
    const rect = layer.current!.getBoundingClientRect();
    const scale = W / rect.width;
    return [...(page.current?.querySelectorAll<HTMLElement>(BLOCKS) ?? [])].map((element) => {
      const r = element.getBoundingClientRect();
      const at: Box = { x: (r.left - rect.left) * scale, y: (r.top - rect.top) * scale, w: r.width * scale, h: r.height * scale };
      return { text: (element.innerText || "").trim(), at };
    });
  };

  /** `aiLassoFinish`: a short stroke picks the smallest block under it; a ring takes its own box, clamped to the screen. */
  const finish = (ring: Point[]) => {
    let length = 0;
    for (let i = 1; i < ring.length; i++) length += Math.hypot(ring[i].x - ring[i - 1].x, ring[i].y - ring[i - 1].y);
    const all = blocks();
    let area: Box;
    if (length < 40 && ring[0]) {
      const tap = ring[0];
      const hits = all.filter(({ at }) => tap.x >= at.x && tap.x <= at.x + at.w && tap.y >= at.y && tap.y <= at.y + at.h);
      const hit = hits.sort((a, b) => a.at.w * a.at.h - b.at.w * b.at.h)[0];
      if (!hit) {
        setPoints([]);
        setMessage("Draw a bigger circle");
        return;
      }
      area = { x: hit.at.x - 6, y: hit.at.y - 6, w: hit.at.w + 12, h: hit.at.h + 12 };
    } else {
      const xs = ring.map((p) => p.x);
      const ys = ring.map((p) => p.y);
      area = { x: Math.min(...xs) - 8, y: Math.min(...ys) - 8, w: Math.max(...xs) - Math.min(...xs) + 16, h: Math.max(...ys) - Math.min(...ys) + 16 };
    }
    const left = Math.min(Math.max(area.x, 6), W - 60);
    const top = Math.min(Math.max(area.y, 6), H - 60);
    const right = Math.min(Math.max(area.x + area.w, left + 56), W - 6);
    const bottom = Math.min(Math.max(area.y + area.h, top + 56), H - 6);
    const frame = { x: left, y: top, w: right - left, h: bottom - top };
    const inside = all.filter(({ text, at }) => {
      const w = Math.min(at.x + at.w, frame.x + frame.w) - Math.max(at.x, frame.x);
      const h = Math.min(at.y + at.h, frame.y + frame.h) - Math.max(at.y, frame.y);
      return text && w > 0 && h > 0 && w * h >= 0.35 * at.w * at.h;
    });
    // A block inside another (a paragraph in a list item) is said once.
    const said = inside.filter(({ at }, index) => !inside.some((other, j) => j !== index && other.at.w * other.at.h > at.w * at.h && at.x >= other.at.x && at.y >= other.at.y && at.x + at.w <= other.at.x + other.at.w && at.y + at.h <= other.at.y + other.at.h));
    setText(said.map((block) => block.text).join(" "));
    setMessage(said.length ? "Picked some text from the page" : "There is no text to read in this area");
    setPoints([]);
    setBox(frame);
    setFramed(false);
    requestAnimationFrame(() => setFramed(true));
  };

  useEffect(() => {
    if (!demo) return;
    let frame = 0;
    let start = 0;
    const draw = () => {
      const target = blocks().find((block) => block.text.length > 60 && block.at.y > TOP + 40);
      if (!target) return;
      const cx = target.at.x + target.at.w / 2;
      const cy = target.at.y + target.at.h / 2;
      const rx = target.at.w / 2 + 12;
      const ry = target.at.h / 2 + 18;
      const began = performance.now();
      const step = (now: number) => {
        const t = Math.min((now - began) / 1100, 1);
        const count = Math.max(2, Math.round(40 * t));
        const ring = Array.from({ length: count }, (_, i) => {
          const a = -Math.PI * 0.6 + (i / 39) * Math.PI * 2.1;
          return { x: cx + rx * Math.cos(a) * (1 + 0.04 * Math.sin(i)), y: cy + ry * Math.sin(a) };
        });
        setPoints(ring);
        if (t < 1) frame = requestAnimationFrame(step);
        else window.setTimeout(() => finish(ring), 160);
      };
      frame = requestAnimationFrame(step);
    };
    // The ring draws itself once, when the phone has scrolled into view.
    const seen = new IntersectionObserver(
      ([entry]) => {
        if (!entry.isIntersecting) return;
        seen.disconnect();
        start = window.setTimeout(draw, 700);
      },
      { threshold: 0.6 },
    );
    if (layer.current) seen.observe(layer.current);
    return () => {
      seen.disconnect();
      window.clearTimeout(start);
      cancelAnimationFrame(frame);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [demo]);

  const down = (event: PointerEvent) => {
    if (box) return;
    drawing.current = true;
    event.currentTarget.setPointerCapture(event.pointerId);
    setPoints([local(event.clientX, event.clientY)]);
  };
  const move = (event: PointerEvent) => {
    if (!drawing.current) return;
    const next = local(event.clientX, event.clientY);
    setPoints((list) => {
      const last = list[list.length - 1];
      return last && Math.hypot(next.x - last.x, next.y - last.y) < 2 ? list : [...list, next];
    });
  };
  const up = () => {
    if (!drawing.current) return;
    drawing.current = false;
    finish(points);
  };

  const redo = () => {
    setBox(null);
    setText("");
    setPoints([]);
    setMessage(HINT);
  };

  const below = box ? box.y + box.h + 70 < H - 40 : true;
  const actionsTop = box ? (below ? box.y + box.h + 12 : Math.max(70, box.y - 58)) : 0;

  return (
    <div className="pp-lasso" ref={layer} role="dialog" aria-label="Lasso">
      <div
        className="pp-lasso-wash"
        data-on={!box || undefined}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={up}
        onPointerCancel={up}
      />
      {points.length > 1 && (
        <svg className="pp-lasso-stroke" viewBox={`0 0 ${W} ${H}`} aria-hidden="true">
          <defs>
            <linearGradient id="pp-lasso-ink" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="400" y2="800">
              <stop offset="0" stopColor="#5584FB" />
              <stop offset="0.5" stopColor="#53D2F0" />
              <stop offset="1" stopColor="#8FADFF" />
            </linearGradient>
          </defs>
          <polyline points={points.map((p) => `${p.x},${p.y}`).join(" ")} />
        </svg>
      )}
      {box && (
        <>
          <div className="pp-lasso-hole" style={{ left: box.x, top: box.y, width: box.w, height: box.h }} aria-hidden="true" />
          <div
            className="pp-lasso-frame"
            data-on={framed || undefined}
            style={{ left: box.x - 2, top: box.y - 2, width: box.w + 4, height: box.h + 4 }}
            aria-hidden="true"
          />
          <div className="pp-lasso-actions" style={{ top: actionsTop }}>
            {text && (
              <>
                <button type="button" onClick={() => onExplain(text)}>
                  <SidMark width={12} color="var(--brand)" />
                  Explain
                </button>
                <button type="button" onClick={() => onSummary(text)}>
                  3-line summary
                </button>
                <button type="button" onClick={() => onAsk(text)}>
                  <SidMark width={12} color="var(--brand)" />
                  Ask
                </button>
              </>
            )}
            <button type="button" data-ghost onClick={redo}>
              Redo
            </button>
          </div>
        </>
      )}
      <div className="pp-lasso-hint" data-hidden={points.length > 1 || undefined}>
        <span>{message}</span>
        <button type="button" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </div>
  );
}

/** What Sid says about a picked part, written in advance for the preview from the part's own sentences. */
export function lassoAnswer(text: string, summary: boolean): string[] {
  const sentences = text
    .replace(/\s+/g, " ")
    .split(/(?<=[.!?])\s+/)
    .map((sentence) => (sentence.length > 130 ? `${sentence.slice(0, 128)}…` : sentence))
    .filter(Boolean);
  if (summary) return ["Here is that part in short.", ...sentences.slice(0, 3)];
  return ["Here is what that part says, in plain words.", ...sentences.slice(0, 2), "Ask me about any of it."];
}
