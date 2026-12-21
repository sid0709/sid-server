// The small line icons the show's window draws, and a site's letter icon. Stroke icons follow the app's 24-unit grid.

import type { ReactNode } from "react";
import { SID_MARK_PATH, SID_MARK_VIEWBOX } from "../data/sid-mark";
import type { Fav } from "./missions";

const PATHS = {
  back: <path d="M15 18l-6-6 6-6" />,
  forward: <path d="M9 6l6 6-6 6" />,
  reload: <path d="M20 11a8 8 0 1 0-2.3 5.7M20 5v6h-6" />,
  star: <path d="M12 3.5l2.6 5.3 5.9.9-4.3 4.1 1 5.8L12 16.9l-5.2 2.7 1-5.8L3.5 9.7l5.9-.9z" />,
  link: <path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1" />,
  puzzle: <path d="M9 4h3v2a2 2 0 1 0 4 0V4h3v5h-2a2 2 0 1 0 0 4h2v7h-5v-2a2 2 0 1 0-4 0v2H5v-5h2a2 2 0 1 0 0-4H5V4z" />,
  plus: <path d="M12 5v14M5 12h14" />,
  chevron: <path d="M6 9l6 6 6-6" />,
  more: <path d="M5 12h.01M12 12h.01M19 12h.01" />,
  check: <path d="M5 12.5l4.2 4.2L19 7" />,
  expand: <path d="M14 4h6v6M10 20H4v-6M20 4l-7 7M4 20l7-7" />,
  close: <path d="M6 6l12 12M18 6L6 18" />,
  send: <path d="M12 19V5M6 11l6-6 6 6" />,
  search: <path d="M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4" />,
  chat: <path d="M4 5h16v11H9l-5 4z" />,
  memory: <path d="M12 3a6 6 0 0 0-3.5 10.9V17h7v-3.1A6 6 0 0 0 12 3zM9.5 21h5" />,
  routine: <path d="M4 12a8 8 0 0 1 14-5.3L20 9M20 4v5h-5M20 12a8 8 0 0 1-14 5.3L4 15M4 20v-5h5" />,
  bell: <path d="M6 16V11a6 6 0 1 1 12 0v5l2 2H4zM10 21h4" />,
  archive: <path d="M4 5h16v4H4zM6 9v10h12V9M10 13h4" />,
  sun: <path d="M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />,
  plane: <path d="M10.5 20l1.5-6-6.5-2.5V9.8L12 11V5.5a1.5 1.5 0 0 1 3 0V11l6.5-1.2v1.7L15 14l1.5 6-3-1.5z" />,
  heart: <path d="M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10z" />,
  lock: <path d="M7 11V8a5 5 0 0 1 10 0v3M5 11h14v10H5z" />,
  pin: <path d="M12 21s7-6.1 7-11.5a7 7 0 1 0-14 0C5 14.9 12 21 12 21zM12 12a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5z" />,
  calendar: <path d="M4 6h16v14H4zM4 10h16M9 3v4M15 3v4" />,
  user: <path d="M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21a8 8 0 0 1 16 0" />,
  key: <path d="M14.5 9.5a4 4 0 1 0-3.1 3.9L19 21h2v-3h-2v-2h-2l-2.6-2.6" />,
} satisfies Record<string, ReactNode>;

export type IconName = keyof typeof PATHS;

export function Icon({ name, size = 16, stroke = 2 }: { name: IconName; size?: number; stroke?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={stroke}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      style={{ flex: "none" }}
    >
      {PATHS[name]}
    </svg>
  );
}

/** A site's icon: its letter on its colour, as the tab list and the agent's chips show it. */
export function FavBadge({ fav, size = 16 }: { fav: Fav; size?: number }) {
  return (
    <span
      className="ss-fav"
      aria-hidden="true"
      style={{
        width: size,
        height: size,
        borderRadius: Math.round(size * 0.28),
        background: fav.bg,
        color: fav.fg,
        fontSize: Math.round(size * (fav.letter.length > 1 ? 0.48 : 0.62)),
      }}
    >
      {fav.letter}
    </span>
  );
}

/** Sid's mark on a blue disc: the agent's face in the panel, the mission chip and the cursor's tag. */
export function SidAvatar({ size }: { size: number }) {
  return (
    <span className="ss-avatar" style={{ width: size, height: size }} aria-hidden="true">
      <svg width={size * 0.68} height={size * 0.68} viewBox={SID_MARK_VIEWBOX}>
        <path d={SID_MARK_PATH} fill="#FFFFFF" fillRule="evenodd" />
      </svg>
    </span>
  );
}
