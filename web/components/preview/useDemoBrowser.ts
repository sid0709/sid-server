"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { START } from "./demo";

// The tabs of a live preview and where each has been: what both previews share. Loading is make-believe: a page "loads"
// for a moment so that the spinners and progress lines have something to show.

export type DemoTab = { id: number; history: string[]; index: number; loading: boolean };

export type DemoBrowser = {
  tabs: DemoTab[];
  active: DemoTab;
  address: string;
  select: (id: number) => void;
  open: (address?: string) => void;
  close: (id: number) => void;
  navigate: (address: string) => void;
  back: () => void;
  forward: () => void;
  reload: () => void;
};

const LOAD_MS = 650;

export function useDemoBrowser(initial: string[], activeIndex = 0): DemoBrowser {
  const next = useRef(initial.length + 1);
  const [tabs, setTabs] = useState<DemoTab[]>(() =>
    initial.map((address, index) => ({ id: index + 1, history: [address], index: 0, loading: false })),
  );
  const [activeId, setActiveId] = useState(activeIndex + 1);
  const timers = useRef(new Map<number, ReturnType<typeof setTimeout>>());

  useEffect(() => {
    const pending = timers.current;
    return () => pending.forEach((timer) => clearTimeout(timer));
  }, []);

  const settle = useCallback((id: number) => {
    clearTimeout(timers.current.get(id));
    timers.current.set(
      id,
      setTimeout(() => setTabs((list) => list.map((tab) => (tab.id === id ? { ...tab, loading: false } : tab))), LOAD_MS),
    );
  }, []);

  const active = tabs.find((tab) => tab.id === activeId) ?? tabs[0];

  const update = useCallback(
    (id: number, change: (tab: DemoTab) => DemoTab, load: boolean) => {
      setTabs((list) => list.map((tab) => (tab.id === id ? { ...change(tab), loading: load } : tab)));
      if (load) settle(id);
    },
    [settle],
  );

  const navigate = useCallback(
    (address: string) =>
      update(
        active.id,
        (tab) => ({ ...tab, history: [...tab.history.slice(0, tab.index + 1), address], index: tab.index + 1 }),
        address !== START,
      ),
    [active.id, update],
  );

  const open = useCallback(
    (address = START) => {
      const id = next.current++;
      setTabs((list) => [...list, { id, history: [address], index: 0, loading: address !== START }]);
      setActiveId(id);
      if (address !== START) settle(id);
    },
    [settle],
  );

  // Closing the last tab leaves a new one on the start page, as the apps do.
  const close = useCallback(
    (id: number) => {
      if (tabs.length === 1) {
        const fresh = next.current++;
        setTabs([{ id: fresh, history: [START], index: 0, loading: false }]);
        setActiveId(fresh);
        return;
      }
      const at = tabs.findIndex((tab) => tab.id === id);
      const rest = tabs.filter((tab) => tab.id !== id);
      setTabs(rest);
      if (id === activeId) setActiveId(rest[Math.min(at, rest.length - 1)].id);
    },
    [tabs, activeId],
  );

  const step = useCallback(
    (by: number) => {
      const index = active.index + by;
      if (index < 0 || index >= active.history.length) return;
      update(active.id, (tab) => ({ ...tab, index }), active.history[index] !== START);
    },
    [active, update],
  );

  return {
    tabs,
    active,
    address: active.history[active.index],
    select: setActiveId,
    open,
    close,
    navigate,
    back: () => step(-1),
    forward: () => step(1),
    reload: () => update(active.id, (tab) => tab, active.history[active.index] !== START),
  };
}

/** Types `lines` out a few characters at a time, as the apps stream an answer; `onDone` runs once all of it shows. */
export function useTypedLines(lines: string[] | null, onDone?: () => void): string[] {
  // The count belongs to the lines it was made for, so new lines start from nothing on their first render.
  const [progress, setProgress] = useState<{ of: string[] | null; count: number }>({ of: null, count: 0 });
  const total = lines?.reduce((sum, line) => sum + line.length, 0) ?? 0;
  const shown = progress.of === lines ? progress.count : 0;
  const done = useRef(onDone);
  done.current = onDone;
  const timer = useRef<ReturnType<typeof setInterval>>(undefined);

  useEffect(() => {
    if (!lines) return;
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      setProgress({ of: lines, count: total });
      return;
    }
    setProgress({ of: lines, count: 0 });
    timer.current = setInterval(
      () => setProgress((now) => (now.of === lines ? { of: lines, count: Math.min(total, now.count + 4) } : now)),
      16,
    );
    return () => clearInterval(timer.current);
  }, [lines, total]);

  const finished = lines !== null && progress.of === lines && progress.count >= total;
  useEffect(() => {
    if (!finished) return;
    clearInterval(timer.current);
    done.current?.();
  }, [finished]);

  if (!lines) return [];
  let left = shown;
  return lines.map((line) => {
    const part = line.slice(0, Math.max(0, left));
    left -= line.length;
    return part;
  });
}
