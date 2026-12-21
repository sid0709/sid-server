"use client";

// The hero's Mac preview: Sid's agent at work, played like the ad recordings it comes from (sid-ads, the scene cuts).
// Three chapters play in turn (book a meeting, compare and sum up, plan a trip); a chapter's button starts it over.

import { vars } from "../../../lib/css";
import { useReducedMotion } from "../../../lib/motion";
import FitToWidth from "../../FitToWidth";
import { STAGE_H, STAGE_W } from "./kit";
import { CHAPTERS, MISSIONS } from "./missions";
import { Stage } from "./Stage";
import { useShow } from "./useShow";

export default function MacAgentShow({ dark }: { dark: boolean }) {
  const reduced = useReducedMotion();
  const { view, chapter, pick, refs } = useShow(reduced);
  const steps = view.mission?.st ?? [];
  const done = steps.length ? steps.filter((state) => state === "done").length / steps.length : 0;

  return (
    <div className="ss-show">
      <div className="ss-chapters" role="group" aria-label="Pick what the agent does">
        {CHAPTERS.map((key, i) => (
          <button
            key={key}
            type="button"
            className="ss-chapter"
            aria-pressed={key === chapter}
            onClick={() => pick(key)}
            style={vars({ "--p": key === chapter ? done : 0 })}
          >
            <span className="ss-chapternum">{String(i + 1).padStart(2, "0")}</span>
            {MISSIONS[key].chip}
            <i aria-hidden="true" />
          </button>
        ))}
      </div>
      <FitToWidth width={STAGE_W} height={STAGE_H}>
        <Stage view={view} refs={refs} dark={dark} reduced={reduced} />
      </FitToWidth>
    </div>
  );
}
