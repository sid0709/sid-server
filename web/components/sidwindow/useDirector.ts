"use client";

// Runs one errand's timeline. It moves only while the window is on screen and the browser tab is in front; the
// visitor can pause it, take the tab over, stop it, answer its card or play it again. With reduced motion the errand
// goes straight to how it ends, with no pointer travelling.

import { useCallback, useEffect, useRef, useState } from "react";
import { makeKit, Stopped, type Control } from "./kit";
import { ERRANDS, type ErrandKey } from "./missions";
import { makeScene } from "./scene";
import { SCRIPTS } from "./scripts";
import { opening, type Run, type ShowView, type Stands } from "./view";

export function useDirector(errand: ErrandKey, onEnd?: () => void, landing = false) {
  const [view, setView] = useState<ShowView>(() => opening(errand));
  const [take, setTake] = useState(0);
  const [paused, setPaused] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const sid = useRef<HTMLDivElement>(null);
  const you = useRef<HTMLDivElement>(null);
  const control = useRef<Control>({ stopped: true, paused: true, fast: false });
  const hold = useRef({ onScreen: false, hidden: false, user: false, taken: false });
  const before = useRef<Stands>("working");
  const ended = useRef(onEnd);
  ended.current = onEnd;

  const sync = useCallback(() => {
    const h = hold.current;
    control.current.paused = !h.onScreen || h.hidden || h.user || h.taken;
  }, []);

  useEffect(() => {
    const node = root.current;
    if (!node) return;
    const observer = new IntersectionObserver(
      ([entry]) => {
        hold.current.onScreen = entry.isIntersecting && entry.intersectionRatio >= .24;
        sync();
      },
      { threshold: 0.25 },
    );
    observer.observe(node);
    const visibility = () => {
      hold.current.hidden = document.hidden;
      sync();
    };
    document.addEventListener("visibilitychange", visibility);
    return () => {
      observer.disconnect();
      document.removeEventListener("visibilitychange", visibility);
    };
  }, [sync]);

  useEffect(() => {
    const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const ctl: Control = { stopped: false, paused: true, fast: still, pace: landing ? .59 : 1 };
    control.current = ctl;
    hold.current.taken = false;
    hold.current.user = false;
    setPaused(false);
    sync();
    setView(opening(errand));
    for (const node of [sid.current, you.current]) if (node) node.style.opacity = "0";

    const kit = makeKit(ctl, { root: () => root.current, sid: () => sid.current, you: () => you.current });
    const scene = makeScene(kit, errand, setView, landing);
    (async () => {
      try {
        await kit.wait(60);
        await SCRIPTS[errand](scene, ctl);
        if (still) return;
        // Time to read how it ended, then on to the next.
        await kit.wait(7000);
        if (ended.current) ended.current();
        else setTake((n) => n + 1);
      } catch (error) {
        if (!(error instanceof Stopped)) throw error;
      }
    })();
    return () => {
      ctl.stopped = true;
    };
  }, [errand, take, sync, landing]);

  // The count the panel shows while the run works.
  useEffect(() => {
    const each = ERRANDS[errand].cost / ERRANDS[errand].seconds;
    const timer = setInterval(() => {
      if (control.current.paused || control.current.stopped || control.current.fast) return;
      setView((v) => (v.run?.stands === "working" ? { ...v, run: { ...v.run, seconds: v.run.seconds + 1, cost: v.run.cost + each } } : v));
    }, 1000);
    return () => clearInterval(timer);
  }, [errand]);

  const run = (change: (r: Run) => Run) => setView((v) => (v.run ? { ...v, run: change(v.run) } : v));

  const actions = {
    answer: (allow: boolean) => control.current.answer?.(allow),
    takeOver: () => {
      hold.current.taken = true;
      sync();
      for (const node of [sid.current, you.current]) if (node) node.style.opacity = "0";
      run((r) => {
        before.current = r.stands;
        return { ...r, stands: "taken" };
      });
    },
    giveBack: () => {
      hold.current.taken = false;
      sync();
      run((r) => ({ ...r, stands: before.current }));
    },
    stop: () => {
      control.current.stopped = true;
      for (const node of [sid.current, you.current]) if (node) node.style.opacity = "0";
      setView((v) =>
        v.run
          ? {
              ...v,
              permission: null,
              tabs: v.tabs.map((tab) => ({ ...tab, loading: false })),
              run: { ...v.run, stands: "stopped", open: true },
            }
          : v,
      );
    },
    toggleSteps: () => {
      // A visitor reading the steps keeps this errand on screen: it does not move on by itself.
      control.current.stopped = true;
      run((r) => ({ ...r, open: !r.open }));
    },
  };

  const togglePause = () => {
    hold.current.user = !hold.current.user;
    setPaused(hold.current.user);
    sync();
  };

  return { view, refs: { root, sid, you }, actions, paused, togglePause, replay: () => setTake((n) => n + 1) };
}
