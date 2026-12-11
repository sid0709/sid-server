"use client";

import { useEffect } from "react";

/**
 * Page-wide effects, mounted once:
 *  - [data-reveal] elements fade up when they scroll into view (all visible at once for reduced motion),
 *  - [data-spot] cards get a light that follows the pointer,
 *  - the header's progress line follows the scroll.
 * Without JavaScript none of this runs and everything stays visible.
 */
export default function FX() {
  useEffect(() => {
    const root = document.documentElement;
    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const targets = document.querySelectorAll<HTMLElement>("[data-reveal]");

    let observer: IntersectionObserver | undefined;
    if (reduced || !("IntersectionObserver" in window)) {
      targets.forEach((el) => el.classList.add("in"));
    } else {
      observer = new IntersectionObserver(
        (entries) => {
          for (const entry of entries) {
            if (!entry.isIntersecting) continue;
            entry.target.classList.add("in");
            observer?.unobserve(entry.target);
          }
        },
        { rootMargin: "0px 0px -8% 0px", threshold: 0.06 },
      );
      targets.forEach((el) => observer?.observe(el));
    }
    root.dataset.fx = "ready";

    let pointerFrame = 0;
    let pointer: PointerEvent | null = null;
    const onPointer = (event: PointerEvent) => {
      pointer = event;
      if (pointerFrame) return;
      pointerFrame = requestAnimationFrame(() => {
        pointerFrame = 0;
        const card = (pointer?.target as Element | null)?.closest<HTMLElement>("[data-spot]");
        if (!card || !pointer) return;
        const box = card.getBoundingClientRect();
        card.style.setProperty("--mx", `${pointer.clientX - box.left}px`);
        card.style.setProperty("--my", `${pointer.clientY - box.top}px`);
      });
    };

    let scrollFrame = 0;
    const onScroll = () => {
      if (scrollFrame) return;
      scrollFrame = requestAnimationFrame(() => {
        scrollFrame = 0;
        const room = root.scrollHeight - window.innerHeight;
        root.style.setProperty("--scroll", room > 0 ? String(Math.min(1, window.scrollY / room)) : "0");
      });
    };

    document.addEventListener("pointermove", onPointer, { passive: true });
    window.addEventListener("scroll", onScroll, { passive: true });
    onScroll();

    return () => {
      observer?.disconnect();
      document.removeEventListener("pointermove", onPointer);
      window.removeEventListener("scroll", onScroll);
      cancelAnimationFrame(pointerFrame);
      cancelAnimationFrame(scrollFrame);
    };
  }, []);

  return null;
}
