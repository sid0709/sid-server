import type { ReactNode } from "react";

const svgProps = {
  width: 18,
  height: 18,
  viewBox: "0 0 24 24",
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 2,
  "aria-hidden": true,
} as const;

const platforms: { name: string; icon: ReactNode }[] = [
  {
    name: "macOS",
    icon: (
      <svg {...svgProps}>
        <rect x="3" y="4" width="18" height="12" rx="2" />
        <line x1="2" y1="20" x2="22" y2="20" />
      </svg>
    ),
  },
  {
    name: "Windows",
    icon: (
      <svg {...svgProps}>
        <rect x="3" y="3" width="8" height="8" />
        <rect x="13" y="3" width="8" height="8" />
        <rect x="3" y="13" width="8" height="8" />
        <rect x="13" y="13" width="8" height="8" />
      </svg>
    ),
  },
  {
    name: "Linux",
    icon: (
      <svg {...svgProps}>
        <polyline points="4 17 10 11 4 5" />
        <line x1="12" y1="19" x2="20" y2="19" />
      </svg>
    ),
  },
  {
    name: "iPhone / iPad",
    icon: (
      <svg {...svgProps}>
        <rect x="6" y="2" width="12" height="20" rx="3" />
        <line x1="12" y1="18" x2="12.01" y2="18" />
      </svg>
    ),
  },
];

// Short facts, all taken from what the sections below say.
const promises = [
  "Zero telemetry",
  "Local Memory Vault",
  "Ask before acting",
  "Bring your own model",
  "Chromium on desktop",
  "WebKit on iOS",
  "End-to-end encrypted sync",
  "Per-profile proxy",
  "No agent in Private windows",
  "One Rust core",
];

function Group({ hidden }: { hidden?: boolean }) {
  return (
    <ul className="marquee-group" aria-hidden={hidden ? true : undefined}>
      {promises.map((text) => (
        <li key={text}>
          <i aria-hidden="true"></i>
          {text}
        </li>
      ))}
    </ul>
  );
}

export default function Strip() {
  return (
    <section className="strip" aria-label="Supported platforms">
      <div className="container strip-inner">
        <ul className="platform-list">
          {platforms.map(({ name, icon }) => (
            <li className="platform-item" key={name}>
              {icon}
              {name}
            </li>
          ))}
        </ul>
        <p className="platforms-caption">
          One Rust core, the browser engine each platform trusts: Chromium on desktop, WebKit on iOS.
        </p>
      </div>
      <div className="marquee" aria-label="What Sid promises">
        <div className="marquee-track">
          <Group />
          <Group hidden />
        </div>
      </div>
    </section>
  );
}
