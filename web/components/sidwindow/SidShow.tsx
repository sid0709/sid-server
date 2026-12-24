"use client";

// The Sid window with an errand running in it, scaled to the width it is given. With `picker` the visitor chooses
// the errand, and they follow one another; without it, one errand plays and plays again.

import { useEffect, useRef, useState } from "react";
import { ERRANDS, ERRAND_KEYS, type ErrandKey } from "./missions";
import { STAGE_H, STAGE_W } from "./kit";
import { useDirector } from "./useDirector";
import { SidWindow } from "./Window";
import "./css/window.css";
import "./css/strip.css";
import "./css/chrome.css";
import "./css/panel.css";
import "./css/run.css";
import "./css/sites.css";
import "./css/calendar.css";
import "./css/research.css";
import "./css/flights.css";
import "./css/stays.css";
import "./css/forms.css";

export default function SidShow({ errand: first = "meet", picker = false }: { errand?: ErrandKey; picker?: boolean }) {
  const [errand, setErrand] = useState<ErrandKey>(first);
  const next = picker ? () => setErrand((e) => ERRAND_KEYS[(ERRAND_KEYS.indexOf(e) + 1) % ERRAND_KEYS.length]) : undefined;
  const { view, refs, actions, paused, togglePause, replay } = useDirector(errand, next);
  const fit = useRef<HTMLDivElement>(null);
  const [scale, setScale] = useState(0);

  useEffect(() => {
    const node = fit.current;
    if (!node) return;
    const follow = () => setScale(node.clientWidth / STAGE_W);
    follow();
    const observer = new ResizeObserver(follow);
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  const waiting = view.run?.stands === "leave";
  const status = waiting
    ? "Sid is waiting for you: answer the permission card."
    : view.run?.stands === "taken"
      ? "You have the tab. Give it back to let Sid go on."
      : "A scripted errand on made-up sites. Take over, stop, or answer when Sid asks.";

  return (
    <div className="sw-show">
      {picker && (
        <div className="sw-picker" role="group" aria-label="Choose an errand">
          {ERRAND_KEYS.map((key) => (
            <button key={key} type="button" aria-pressed={key === errand} onClick={() => (key === errand ? replay() : setErrand(key))}>
              {ERRANDS[key].chip}
            </button>
          ))}
        </div>
      )}
      <div ref={fit} className="sw-fit" style={{ aspectRatio: `${STAGE_W} / ${STAGE_H}` }}>
        <div
          ref={refs.root}
          className="sw"
          role="group"
          aria-label={`Sid for Mac: ${ERRANDS[errand].chip.toLowerCase()}, a scripted demonstration`}
          style={{ width: STAGE_W, height: STAGE_H, transform: `scale(${scale || 1})`, visibility: scale ? undefined : "hidden" }}
        >
          <SidWindow view={view} refs={refs} actions={actions} />
        </div>
      </div>
      <div className="sw-controls">
        <p aria-live="polite">{status}</p>
        <button type="button" onClick={togglePause} aria-pressed={paused}>
          {paused ? "Play" : "Pause"}
        </button>
        <button type="button" onClick={replay}>
          Replay
        </button>
      </div>
    </div>
  );
}
