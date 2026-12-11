"use client";

import { useCallback, useEffect, useState } from "react";

/**
 * The story the hero window plays, one stage at a time (milliseconds each):
 *  0 ready · 1 the request is typed · 2 reads the receipt tab · 3 employee id · 4 dates · 5 attachment ·
 *  6 checks the receipt in a cloned tab · 7 stops and asks for the cost center · 8 fills it · 9 submits.
 * Stage 7 is also what the page shows before any script runs: a run that waits for you.
 */
export const STAGE_MS = [700, 2300, 1400, 1300, 1200, 1200, 1400, 3800, 1300, 4400] as const;
export const LAST_STAGE = STAGE_MS.length - 1;
export const REST_STAGE = 7;

export type Mode = "auto" | "paused" | "manual" | "stopped" | "idle";

export function useDemoScript(reducedMotion: boolean) {
  const [stage, setStage] = useState(REST_STAGE);
  const [mode, setMode] = useState<Mode>("auto");

  // Less motion: the window stays on its resting frame until the visitor asks for the replay.
  useEffect(() => {
    if (reducedMotion) {
      setStage(REST_STAGE);
      setMode("idle");
    }
  }, [reducedMotion]);

  useEffect(() => {
    if (mode !== "auto") return;
    const timer = window.setTimeout(() => setStage((s) => (s >= LAST_STAGE ? 0 : s + 1)), STAGE_MS[stage]);
    return () => window.clearTimeout(timer);
  }, [stage, mode]);

  const pause = useCallback(() => setMode((m) => (m === "paused" ? "auto" : "paused")), []);
  const takeOver = useCallback(() => setMode((m) => (m === "manual" ? "auto" : "manual")), []);
  const stop = useCallback(() => setMode("stopped"), []);
  const replay = useCallback(() => {
    setStage(0);
    setMode("auto");
  }, []);

  return { stage, mode, pause, takeOver, stop, replay };
}
