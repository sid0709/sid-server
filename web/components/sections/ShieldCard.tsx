"use client";

import { useId, useState } from "react";
import CountUp from "../CountUp";

export default function ShieldCard() {
  const [on, setOn] = useState(true);
  const labelId = useId();

  return (
    <div className="shields-card" data-spot data-reveal data-on={on}>
      <div className="shields-head">
        <strong>Blocked-trackers report</strong>
        <span className="address-pill">Work Profile</span>
      </div>
      <div className="shields-count">
        <CountUp to={on ? 1284 : 0} />
      </div>
      <div className="shields-caption" aria-live="polite">
        {on
          ? "Ads, trackers, and cross-site scripts blocked in this profile"
          : "The shield is off for this site. Turn it on to block them again."}
      </div>
      <div className="diary-row">
        <span id={labelId}>Per-site ad &amp; tracker shield</span>
        <button
          type="button"
          role="switch"
          aria-checked={on}
          aria-labelledby={labelId}
          className="switch"
          onClick={() => setOn(!on)}
        >
          <span className="switch-knob" aria-hidden="true"></span>
          <span className="switch-text" aria-hidden="true">
            {on ? "ON" : "OFF"}
          </span>
        </button>
      </div>
      <div className="diary-row">
        <span>Private window lock (Mac)</span>
        <code>Touch ID</code>
      </div>
      <div className="diary-row">
        <span>One-click safety check</span>
        <code data-ok>Clean</code>
      </div>
    </div>
  );
}
