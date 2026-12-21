"use client";

// Runs the show: one chapter at a time, then the next, round and round. A chapter only moves while the stage is on
// screen and the browser tab is in front; picking a chapter starts it over. With reduced motion every chapter goes
// straight to how it ends, with no cursor travelling, and stays there until another is picked.

import { useEffect, useRef, useState } from "react";
import { makeKit, Stopped, type Control } from "./kit";
import { CHAPTERS, type ChapterKey } from "./missions";
import { makeScene } from "./scene";
import { SCRIPTS } from "./scripts";
import { opening, type ShowView } from "./view";

export type ShowRefs = {
  root: React.RefObject<HTMLDivElement | null>;
  sid: React.RefObject<HTMLDivElement | null>;
  label: React.RefObject<HTMLSpanElement | null>;
  ripple: React.RefObject<HTMLDivElement | null>;
  you: React.RefObject<HTMLDivElement | null>;
};

export function useShow(reduced: boolean) {
  const [chapter, setChapter] = useState<ChapterKey>(CHAPTERS[0]);
  const [take, setTake] = useState(0);
  const [view, setView] = useState<ShowView>(() => opening(CHAPTERS[0]));
  const refs: ShowRefs = {
    root: useRef<HTMLDivElement>(null),
    sid: useRef<HTMLDivElement>(null),
    label: useRef<HTMLSpanElement>(null),
    ripple: useRef<HTMLDivElement>(null),
    you: useRef<HTMLDivElement>(null),
  };
  const control = useRef<Control | null>(null);
  const seen = useRef({ onScreen: false, hidden: false });

  // Off screen, or in a tab in the background: the chapter holds still where it is.
  useEffect(() => {
    const root = refs.root.current;
    if (!root) return;
    const hold = () => {
      if (control.current) control.current.paused = !seen.current.onScreen || seen.current.hidden;
    };
    const observer = new IntersectionObserver(
      ([entry]) => {
        seen.current.onScreen = entry.isIntersecting;
        hold();
      },
      { threshold: 0.2 },
    );
    observer.observe(root);
    const visibility = () => {
      seen.current.hidden = document.hidden;
      hold();
    };
    document.addEventListener("visibilitychange", visibility);
    return () => {
      observer.disconnect();
      document.removeEventListener("visibilitychange", visibility);
    };
    // The refs are stable for the life of the component.
  }, []);

  useEffect(() => {
    const ctl: Control = {
      stopped: false,
      paused: !seen.current.onScreen || seen.current.hidden,
      fast: reduced,
    };
    control.current = ctl;
    setView(opening(chapter));
    for (const node of [refs.sid.current, refs.you.current]) if (node) node.style.opacity = "0";
    if (refs.label.current) refs.label.current.textContent = "Sid";

    const kit = makeKit(ctl, {
      root: () => refs.root.current,
      sid: () => refs.sid.current,
      label: () => refs.label.current,
      ripple: () => refs.ripple.current,
      you: () => refs.you.current,
    });
    const scene = makeScene(kit, chapter, setView);
    (async () => {
      try {
        await kit.wait(60);
        await SCRIPTS[chapter](scene);
        if (reduced) {
          for (const node of [refs.sid.current, refs.you.current]) if (node) node.style.opacity = "0";
          return;
        }
        setChapter(CHAPTERS[(CHAPTERS.indexOf(chapter) + 1) % CHAPTERS.length]);
      } catch (error) {
        if (!(error instanceof Stopped)) throw error;
      }
    })();
    return () => {
      ctl.stopped = true;
    };
  }, [chapter, take, reduced]);

  const pick = (next: ChapterKey) => {
    if (next === chapter) setTake((n) => n + 1);
    else setChapter(next);
  };

  return { view, chapter, pick, refs };
}
