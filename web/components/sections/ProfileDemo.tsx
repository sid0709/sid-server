"use client";

import { useState } from "react";
import { vars } from "../../lib/css";

const profiles = [
  { label: "Work", name: "Work", color: "Cobalt", swatch: "#3360e8", proxy: "Direct" },
  { label: "Personal", name: "Personal", color: "Slate", swatch: "#64748b", proxy: "Direct" },
  { label: "QA Proxy", name: "QA", color: "Indigo", swatch: "#6366f1", proxy: "SOCKS5 :1080" },
] as const;

export default function ProfileDemo() {
  const [active, setActive] = useState(0);
  const profile = profiles[active];

  return (
    <div className="vignette profile-demo" style={vars({ "--swatch": profile.swatch })}>
      <div className="profile-pills" role="group" aria-label="Profiles">
        {profiles.map((item, index) => (
          <button
            key={item.label}
            type="button"
            className={active === index ? "profile-pill active" : "profile-pill"}
            aria-pressed={active === index}
            onClick={() => setActive(index)}
          >
            <i className="swatch" style={vars({ "--swatch": item.swatch })} aria-hidden="true"></i>
            {item.label}
          </button>
        ))}
      </div>
      <dl className="identity" aria-live="polite">
        <div>
          <dt>Active identity</dt>
          <dd>
            {profile.name} · {profile.color} · {profile.proxy}
          </dd>
        </div>
        <div>
          <dt>Cookies</dt>
          <dd>Separate from every other profile</dd>
        </div>
      </dl>
    </div>
  );
}
