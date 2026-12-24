// What the explaining diagrams share: fitting a canvas to its column in a wide or a narrow layout, the frame loop
// (only while on screen, one still picture when the visitor asked for less motion), and a few shapes.

"use client";

import { useCallback, useEffect, useRef } from "react";

export type Size = { width: number; height: number };
export type Frame = { c: CanvasRenderingContext2D; narrow: boolean; still: boolean; now: number };

const FONT = '"Inter Variable", system-ui, sans-serif';

export function useCanvas(size: (narrow: boolean) => Size, draw: (frame: Frame) => void) {
  const ref = useRef<HTMLCanvasElement>(null);
  const latest = useRef({ size, draw });
  latest.current = { size, draw };
  const repaint = useRef<() => void>(() => {});

  useEffect(() => {
    const el = ref.current;
    const room = el?.parentElement;
    const c = el?.getContext("2d");
    if (!el || !room || !c) return;
    const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    let narrow = false;
    let scale = 1;
    let visible = true;
    let handle = 0;
    const paint = () => {
      const { width, height } = latest.current.size(narrow);
      c.setTransform(scale, 0, 0, scale, 0, 0);
      c.clearRect(0, 0, width, height);
      latest.current.draw({ c, narrow, still, now: performance.now() });
    };
    const fit = () => {
      narrow = room.clientWidth < 720;
      const { width, height } = latest.current.size(narrow);
      const shown = Math.min(room.clientWidth, narrow ? 440 : width);
      const ratio = Math.min(window.devicePixelRatio || 1, 2);
      el.style.width = `${shown}px`;
      el.style.height = `${Math.round((height * shown) / width)}px`;
      el.width = Math.round(shown * ratio);
      el.height = Math.round(((height * shown) / width) * ratio);
      scale = (shown / width) * ratio;
      paint();
    };
    fit();
    repaint.current = paint;
    const sized = new ResizeObserver(fit);
    sized.observe(room);
    const seen = new IntersectionObserver((entries) => {
      visible = entries.at(-1)?.isIntersecting ?? true;
    });
    seen.observe(el);
    const loop = () => {
      if (visible) paint();
      handle = requestAnimationFrame(loop);
    };
    if (!still) handle = requestAnimationFrame(loop);
    return () => {
      cancelAnimationFrame(handle);
      sized.disconnect();
      seen.disconnect();
    };
  }, []);

  /** Draws again at once: a still picture does not redraw by itself. */
  const redraw = useCallback(() => repaint.current(), []);
  return { ref, redraw };
}

export function box(c: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, fill: string | null, line: string | null, radius = 12, dash: number[] = []) {
  c.beginPath();
  c.roundRect(x, y, w, h, radius);
  if (fill) {
    c.fillStyle = fill;
    c.fill();
  }
  if (line) {
    c.setLineDash(dash);
    c.strokeStyle = line;
    c.lineWidth = 1.25;
    c.stroke();
    c.setLineDash([]);
  }
}

type Words = { size: number; color?: string; weight?: number; align?: CanvasTextAlign; mono?: boolean };

export function text(c: CanvasRenderingContext2D, words: string, x: number, y: number, { size, color = "#111111", weight = 400, align = "left", mono = false }: Words) {
  c.font = `${weight} ${size}px ${mono ? "ui-monospace, Consolas, monospace" : FONT}`;
  c.fillStyle = color;
  c.textAlign = align;
  c.fillText(words, x, y);
}

export const ease = (v: number) => {
  const q = Math.max(0, Math.min(1, v));
  return q < 0.5 ? 4 * q * q * q : 1 - (-2 * q + 2) ** 3 / 2;
};
