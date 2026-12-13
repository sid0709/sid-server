"use client";

import { useEffect, useRef } from "react";

/**
 * The hero's background (aurora, dot grid) and the pointer effect that belongs to it: the dots light up around the
 * pointer. The live preview below stays still, since it is clicked and typed into. Nothing runs for touch screens or
 * reduced motion.
 */
export default function HeroPointer() {
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const hero = ref.current?.closest<HTMLElement>(".hero");
    if (!hero) return;
    if (window.matchMedia("(prefers-reduced-motion: reduce), (hover: none)").matches) return;

    let frame = 0;
    let event: PointerEvent | null = null;

    const apply = () => {
      frame = 0;
      if (!event) return;
      const area = hero.getBoundingClientRect();
      hero.style.setProperty("--hx", `${event.clientX - area.left}px`);
      hero.style.setProperty("--hy", `${event.clientY - area.top}px`);
    };

    const onMove = (e: PointerEvent) => {
      event = e;
      if (!frame) frame = requestAnimationFrame(apply);
    };
    const onLeave = () => {
      event = null;
    };

    hero.addEventListener("pointermove", onMove, { passive: true });
    hero.addEventListener("pointerleave", onLeave);
    return () => {
      hero.removeEventListener("pointermove", onMove);
      hero.removeEventListener("pointerleave", onLeave);
      cancelAnimationFrame(frame);
    };
  }, []);

  return (
    <div className="hero-bg" ref={ref} aria-hidden="true">
      <div className="aurora">
        <i></i>
        <i></i>
        <i></i>
      </div>
      <div className="hero-dots"></div>
      <div className="hero-dots hero-dots-lit"></div>
    </div>
  );
}
