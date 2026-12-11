"use client";

import { useEffect, useRef } from "react";

/**
 * The hero's background (aurora, dot grid) and the pointer effects that belong to it: the dots light up around the
 * pointer and the window leans a few degrees toward it. Nothing runs for touch screens or reduced motion.
 */
export default function HeroPointer() {
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const hero = ref.current?.closest<HTMLElement>(".hero");
    const demo = hero?.querySelector<HTMLElement>(".demo-wrap");
    if (!hero || !demo) return;
    if (window.matchMedia("(prefers-reduced-motion: reduce), (hover: none)").matches) return;

    let frame = 0;
    let event: PointerEvent | null = null;

    const apply = () => {
      frame = 0;
      if (!event) return;
      const area = hero.getBoundingClientRect();
      hero.style.setProperty("--hx", `${event.clientX - area.left}px`);
      hero.style.setProperty("--hy", `${event.clientY - area.top}px`);
      const box = demo.getBoundingClientRect();
      const dx = (event.clientX - (box.left + box.width / 2)) / window.innerWidth;
      const dy = (event.clientY - (box.top + box.height / 2)) / window.innerHeight;
      demo.style.setProperty("--ry", `${Math.max(-1, Math.min(1, dx * 2)) * 3.2}deg`);
      demo.style.setProperty("--rx", `${Math.max(-1, Math.min(1, dy * 2)) * -2.4}deg`);
    };

    const onMove = (e: PointerEvent) => {
      event = e;
      if (!frame) frame = requestAnimationFrame(apply);
    };
    const onLeave = () => {
      event = null;
      demo.style.setProperty("--rx", "0deg");
      demo.style.setProperty("--ry", "0deg");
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
