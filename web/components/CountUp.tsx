"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { useReducedMotion } from "../lib/motion";

type Props = {
  to: number;
  /** Milliseconds for a full count. */
  duration?: number;
};

/**
 * A number that counts up when it scrolls into view, and counts to a new value when `to` changes.
 * The server renders the final number, so the page is complete before any script runs.
 */
export default function CountUp({ to, duration = 1500 }: Props) {
  const reduced = useReducedMotion();
  const ref = useRef<HTMLSpanElement>(null);
  const [value, setValue] = useState(to);
  const shown = useRef(to);
  const frame = useRef(0);
  const first = useRef(true);

  const run = useCallback(
    (from: number, target: number) => {
      cancelAnimationFrame(frame.current);
      const start = performance.now();
      const tick = (now: number) => {
        const t = Math.min(1, (now - start) / duration);
        const eased = 1 - Math.pow(1 - t, 3);
        shown.current = Math.round(from + (target - from) * eased);
        setValue(shown.current);
        if (t < 1) frame.current = requestAnimationFrame(tick);
      };
      frame.current = requestAnimationFrame(tick);
    },
    [duration],
  );

  // First count: from zero, once the number is on screen.
  useEffect(() => {
    const el = ref.current;
    if (!el || reduced) return;
    shown.current = 0;
    setValue(0);
    const box = el.getBoundingClientRect();
    if (box.top < window.innerHeight && box.bottom > 0) {
      run(0, to);
      return;
    }
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (!entry.isIntersecting) return;
        run(0, to);
        observer.disconnect();
      },
      { threshold: 0.5 },
    );
    observer.observe(el);
    return () => observer.disconnect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [reduced]);

  // Later changes of the target.
  useEffect(() => {
    if (first.current) {
      first.current = false;
      return;
    }
    if (reduced) {
      shown.current = to;
      setValue(to);
      return;
    }
    run(shown.current, to);
  }, [to, reduced, run]);

  useEffect(() => () => cancelAnimationFrame(frame.current), []);

  return <span ref={ref}>{value.toLocaleString("en-US")}</span>;
}
