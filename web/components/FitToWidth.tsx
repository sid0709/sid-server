"use client";

import { useLayoutEffect, useRef, type ReactNode } from "react";
import { vars } from "../lib/css";

type Props = {
  /** The width in px the content is laid out at, on every screen. */
  width: number;
  /** The height in px the content has at that width. Only the first paint uses it; the measured height replaces it. */
  height: number;
  children: ReactNode;
};

/**
 * Lays its content out at one fixed design width and scales the finished picture down to the width that is available,
 * so a mock-up is exactly the same picture on a phone as on a desktop instead of reflowing. fit.css works the scale out
 * by itself, so the first paint is already right and a resize or a rotation needs no script. What this adds once the
 * page is live: it keeps the box as tall as the picture really is, and it checks that the browser drew the scale it
 * should have. A browser that cannot do the CSS version (container units and trigonometry in calc date from 2022 and
 * 2023) gets the number from here instead.
 */
export default function FitToWidth({ width, height, children }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const stage = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => {
    const outer = box.current;
    const inner = stage.current;
    if (!outer || !inner) return;
    const follow = () => {
      const wanted = Math.min(1, outer.clientWidth / width);
      // Look at what the stylesheet alone draws; only when that is wrong does the number from here take over.
      outer.style.removeProperty("--fit-scale");
      const drawn = new DOMMatrixReadOnly(getComputedStyle(inner).transform).a;
      if (Math.abs(drawn - wanted) > 0.01) outer.style.setProperty("--fit-scale", String(wanted));
      outer.style.setProperty("--fit-h", `${inner.offsetHeight}px`);
    };
    follow();
    const observer = new ResizeObserver(follow);
    observer.observe(outer);
    observer.observe(inner);
    return () => observer.disconnect();
  }, [width]);

  return (
    <div ref={box} className="fit" style={vars({ "--fit-w": `${width}px`, "--fit-h": `${height}px` })}>
      <div className="fit-box">
        <div ref={stage} className="fit-stage">
          {children}
        </div>
      </div>
    </div>
  );
}
