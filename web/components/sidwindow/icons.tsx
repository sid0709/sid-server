// Glyphs. `AppIcon` draws the app's own artwork, copied with its stroke widths from the desktop crate
// (crates/desktop/src/icons*.rs, agent-home/src/assets.rs, design-ui/src/glyph.rs). `Icon` is the small set the
// made-up sites draw with.

import type { ReactNode } from "react";
import type { Fav } from "./missions";
import { SID_MARK_PATHS } from "./mark";

const dots = (pts: [number, number][], r: number) => pts.map(([x, y]) => <circle key={`${x}-${y}`} cx={x} cy={y} r={r} fill="currentColor" />);

/** [stroke width, artwork]; a width of 0 is a filled glyph. */
const APP = {
  chevronDown: [2.4, <path key="p" d="M6 9l6 6 6-6" />],
  plus: [2.2, <path key="p" d="M12 5v14M5 12h14" />],
  tabClose: [2.8, <path key="p" d="M6 6l12 12M18 6L6 18" />],
  close: [2.3, <path key="p" d="M6 6l12 12M18 6L6 18" />],
  back: [2, <path key="p" d="M19.5 12h-15M11 5.5 4.5 12l6.5 6.5" />],
  forward: [2, <path key="p" d="M4.5 12h15M13 5.5l6.5 6.5-6.5 6.5" />],
  reload: [2, <path key="p" d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3M19.5 4.5v4h-4" />],
  star: [2, <path key="p" d="M12 3.6l2.6 5.3 5.8.8-4.2 4.1 1 5.8L12 16.9l-5.2 2.7 1-5.8-4.2-4.1 5.8-.8z" />],
  link: [
    2,
    <path key="p" d="M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1" />,
  ],
  puzzle: [
    1.9,
    <path
      key="p"
      d="M9 4.5a2 2 0 1 1 4 0V6h3.5a1.5 1.5 0 0 1 1.5 1.5V11h1.5a2 2 0 1 1 0 4H18v3.5a1.5 1.5 0 0 1-1.5 1.5H13v-1.5a2 2 0 1 0-4 0V20H5.5A1.5 1.5 0 0 1 4 18.5V15h1.5a2 2 0 1 0 0-4H4V7.5A1.5 1.5 0 0 1 5.5 6H9z"
    />,
  ],
  guard: [1.9, <path key="p" d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6zM9 12l2 2 4-4" />],
  shield: [2.1, <path key="p" d="M12 3l7 3v5.6c0 4.4-2.9 7.8-7 9.4-4.1-1.6-7-5-7-9.4V6zM9 12l2.2 2.2L15.2 10" />],
  menuDots: [0, <g key="p">{dots([[12, 5.5], [12, 12], [12, 18.5]], 1.8)}</g>],
  more: [0, <g key="p">{dots([[5.5, 12], [12, 12], [18.5, 12]], 1.7)}</g>],
  expand: [1.8, <path key="p" d="M9 4H4v5m0-5 6 6m5 10h5v-5m0 5-6-6" />],
  bookmark: [2, <path key="p" d="M6 4h10a2 2 0 0 1 2 2v14l-7-4-7 4V6a2 2 0 0 1 2-2z" />],
  folder: [1.8, <path key="p" d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />],
  spaceSun: [
    2.2,
    <path key="p" d="M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2.8v2.2M12 19v2.2M2.8 12H5M19 12h2.2M5.5 5.5l1.6 1.6M16.9 16.9l1.6 1.6M5.5 18.5l1.6-1.6M16.9 7.1l1.6-1.6" />,
  ],
  chat: [2.2, <path key="p" d="M20 12a8 8 0 0 1-11.8 7L4 20l1.1-4A8 8 0 1 1 20 12z" />],
  history: [2, <path key="p" d="M3.5 12a8.5 8.5 0 1 0 2.5-6M3.5 4v4.5H8M12 8v4.5l3 2" />],
  runs: [2.2, <path key="p" d="M20 11a8 8 0 0 0-14.6-4.5M4 4v3h3M4 13a8 8 0 0 0 14.6 4.5M20 20v-3h-3" />],
  send: [2.8, <path key="p" d="M12 20.3V4M5.2 10.4L12 3.7l6.8 6.7" />],
  chevronSmall: [2.2, <path key="p" d="M6.1 9.05L12 14.95l5.9-5.9" />],
  clip: [2, <path key="p" d="M20 11.3l-8 8a5 5 0 0 1-7.1-7.1l8.4-8.4a3.3 3.3 0 0 1 4.7 4.7l-8.4 8.4a1.7 1.7 0 0 1-2.4-2.4l7.7-7.6" />],
  sliders: [
    1.92,
    <g key="p">
      <path d="M2.4 5.7h9.7M19.2 5.7h2.4M2.4 12h2.3M11.9 12h9.7M2.4 18.3h9.7M19.2 18.3h2.4" />
      <g strokeWidth="1.36">
        <rect x="12.8" y="3.86" width="5.68" height="3.68" rx="1.84" />
        <rect x="5.44" y="10.16" width="5.68" height="3.68" rx="1.84" />
        <rect x="12.8" y="16.46" width="5.68" height="3.68" rx="1.84" />
      </g>
    </g>,
  ],
  cpu: [
    1.57,
    <g key="p">
      <rect x="4.65" y="4.65" width="14.7" height="14.7" rx=".9" />
      <rect x="8.35" y="8.35" width="7.3" height="7.3" rx=".5" strokeWidth="1.3" />
      <path d="M8.7 2.8v1.8M12 2.8v1.8M15.3 2.8v1.8M8.7 19.4v1.8M12 19.4v1.8M15.3 19.4v1.8M2.8 8.7h1.8M2.8 12h1.8M2.8 15.3h1.8M19.4 8.7h1.8M19.4 12h1.8M19.4 15.3h1.8" />
    </g>,
  ],
  mic: [
    2,
    <g key="p">
      <rect x="9" y="3" width="6" height="12" rx="3" />
      <path d="M5 11v1a7 7 0 0 0 14 0v-1M12 19v3" />
    </g>,
  ],
  timer: [2, <path key="p" d="M12 6a7.5 7.5 0 1 0 0 15 7.5 7.5 0 0 0 0-15zM12 9.5v4l2.5 1.5M9.5 3.5h5" />],
  check: [2.6, <path key="p" d="M5 12.5l4.5 4.5L19 7.5" />],
  chev: [2, <path key="p" d="M6 9l6 6 6-6" />],
} satisfies Record<string, [number, ReactNode]>;

export type AppGlyph = keyof typeof APP;

export function AppIcon({ name, size = 16, weight }: { name: AppGlyph; size?: number; weight?: number }) {
  const [stroke, art] = APP[name];
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke={stroke ? "currentColor" : "none"}
      strokeWidth={weight ?? stroke}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      style={{ flex: "none" }}
    >
      {art}
    </svg>
  );
}

/** Sid's mark, in the blue the app draws it in wherever the agent is shown. */
export function SidMarkGlyph({ size = 28 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 811 811" fill="#3D6CF5" fillRule="evenodd" aria-hidden="true" style={{ flex: "none" }}>
      {SID_MARK_PATHS.map((d) => (
        <path key={d.slice(0, 24)} d={d} />
      ))}
    </svg>
  );
}

const PATHS = {
  back: <path d="M15 18l-6-6 6-6" />,
  forward: <path d="M9 6l6 6-6 6" />,
  plus: <path d="M12 5v14M5 12h14" />,
  chevron: <path d="M6 9l6 6 6-6" />,
  more: <path d="M5 12h.01M12 12h.01M19 12h.01" />,
  check: <path d="M5 12.5l4.2 4.2L19 7" />,
  close: <path d="M6 6l12 12M18 6L6 18" />,
  search: <path d="M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4" />,
  send: <path d="M12 19V5M6 11l6-6 6 6" />,
  lock: <path d="M7 11V8a5 5 0 0 1 10 0v3M5 11h14v10H5z" />,
  pin: <path d="M12 21s7-6.1 7-11.5a7 7 0 1 0-14 0C5 14.9 12 21 12 21zM12 12a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5z" />,
  calendar: <path d="M4 6h16v14H4zM4 10h16M9 3v4M15 3v4" />,
  user: <path d="M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21a8 8 0 0 1 16 0" />,
  heart: <path d="M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10z" />,
  plane: <path d="M10.5 20l1.5-6-6.5-2.5V9.8L12 11V5.5a1.5 1.5 0 0 1 3 0V11l6.5-1.2v1.7L15 14l1.5 6-3-1.5z" />,
  star: <path d="M12 3.5l2.6 5.3 5.9.9-4.3 4.1 1 5.8L12 16.9l-5.2 2.7 1-5.8L3.5 9.7l5.9-.9z" />,
  key: <path d="M14.5 9.5a4 4 0 1 0-3.1 3.9L19 21h2v-3h-2v-2h-2l-2.6-2.6" />,
  sun: <path d="M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />,
} satisfies Record<string, ReactNode>;

export type IconName = keyof typeof PATHS;

export function Icon({ name, size = 16, stroke = 2 }: { name: IconName; size?: number; stroke?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={stroke} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {PATHS[name]}
    </svg>
  );
}

export function FavBadge({ fav, size = 16 }: { fav: Fav; size?: number }) {
  return (
    <span
      className="ss-fav"
      aria-hidden="true"
      style={{
        width: size,
        height: size,
        borderRadius: Math.max(4, Math.round(size * 0.26)),
        background: fav.bg,
        color: fav.fg,
        fontSize: Math.round(size * (fav.letter.length > 1 ? 0.46 : 0.6)),
      }}
    >
      {fav.letter}
    </span>
  );
}
