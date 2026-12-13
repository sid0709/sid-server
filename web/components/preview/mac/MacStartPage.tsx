"use client";

import { useEffect, useState } from "react";
import { resolveInput } from "../demo";
import { MacIcon, SidGlow, SidMark } from "../icons";
import SiteIcon from "./SiteIcon";

// The start page (viewport/start_page.rs, masthead.rs, shortcuts.rs) at the default settings: greeting and clock, the
// Sid mark in the second start color with the Quick motion, the search pill, "Ask the agent" and the seven default
// shortcuts with Add. The app sizes its parts by the window's height, which is 800 here.

const WINDOW_HEIGHT = 800;
const COLOR = "86, 133, 251"; // COLORS[1], 0x5685fb
const DIALS: [string, string][] = [
  ["GitHub", "https://github.com/"],
  ["Wikipedia", "https://www.wikipedia.org/"],
  ["YouTube", "https://www.youtube.com/"],
  ["Hacker News", "https://news.ycombinator.com/"],
  ["Figma", "https://www.figma.com/"],
  ["Linear", "https://linear.app/"],
  ["MDN", "https://developer.mozilla.org/"],
];

function greeting(hour: number) {
  return hour >= 5 && hour < 12 ? "Good morning" : hour >= 12 && hour < 18 ? "Good afternoon" : "Good evening";
}

function useClock() {
  const [now, setNow] = useState<Date | null>(null);
  useEffect(() => {
    setNow(new Date());
    const timer = setInterval(() => setNow(new Date()), 15_000);
    return () => clearInterval(timer);
  }, []);
  return now;
}

type Props = { width: number; dark: boolean; onOpen: (address: string) => void; onAsk: () => void };

export default function MacStartPage({ width, dark, onOpen, onAsk }: Props) {
  const now = useClock();
  const [text, setText] = useState("");
  const [focused, setFocused] = useState(false);
  const markHeight = Math.min(Math.max(Math.min(WINDOW_HEIGHT * 0.14, 1280 * 0.17), 92), 170) * 1.15;
  const markWidth = markHeight * 0.8256;
  const hour = now?.getHours() ?? 9;
  const time = now ? `${hour % 12 === 0 ? 12 : hour % 12}:${String(now.getMinutes()).padStart(2, "0")}` : "";
  const date = now
    ? `${now.toLocaleDateString("en-US", { weekday: "short" })} · ${now.toLocaleDateString("en-US", { month: "short" })} ${now.getDate()}`.toUpperCase()
    : "";

  return (
    <div className="pm-start" data-dark={dark || undefined}>
      <div className="pm-start-vignette" aria-hidden="true" />
      <div className="pm-masthead" style={{ top: Math.min(Math.max(WINDOW_HEIGHT * 0.06, 20), 64) }}>
        <div className="pm-greeting" style={{ fontSize: Math.min(Math.min(Math.max(WINDOW_HEIGHT * 0.038, 24), 38), width * 0.085) }}>
          {now ? greeting(hour) : ""}
        </div>
        <div className="pm-clock">
          <div className="pm-time">
            <span style={{ fontSize: WINDOW_HEIGHT * 0.042, lineHeight: `${WINDOW_HEIGHT * 0.042}px` }}>{time}</span>
            <small>{now ? (hour < 12 ? "AM" : "PM") : ""}</small>
          </div>
          <div className="pm-date">{date}</div>
        </div>
      </div>

      <div className="pm-mark" style={{ width: markWidth, height: markHeight }}>
        {focused && <i className="pm-mark-halo" style={{ boxShadow: `0 0 ${markHeight * 0.5}px rgba(${COLOR}, 0.26)` }} />}
        <SidGlow
          color={`rgb(${COLOR})`}
          style={{
            position: "absolute",
            left: -markHeight * 0.32,
            top: -markHeight * 0.32,
            width: markWidth + markHeight * 0.64,
            height: markHeight * 1.64,
          }}
        />
        <SidMark width={markWidth} color={`rgb(${COLOR})`} style={{ position: "relative" }} />
      </div>

      <form
        className="pm-start-search"
        data-focused={focused || undefined}
        onSubmit={(event) => {
          event.preventDefault();
          if (text.trim()) onOpen(resolveInput(text));
        }}
      >
        <MacIcon name="search" size={18} color="var(--start-muted)" />
        <input
          value={text}
          onChange={(event) => setText(event.target.value)}
          onFocus={() => setFocused(true)}
          onBlur={() => setFocused(false)}
          placeholder="Search or enter address"
          aria-label="Search or enter address"
        />
      </form>

      <button type="button" className="pm-start-ask" onClick={onAsk}>
        <SidMark width={14} color="#3d6cf5" />
        Ask the agent
      </button>

      <div className="pm-dials">
        {DIALS.map(([title, url]) => (
          <button key={title} type="button" className="pm-dial" onClick={() => onOpen(url)}>
            <span className="pm-orb">
              <SiteIcon address={url} size={26} dark={dark} />
            </span>
            <span className="pm-dial-title">{title}</span>
          </button>
        ))}
        <button type="button" className="pm-dial" aria-label="Add a shortcut">
          <span className="pm-orb">
            <MacIcon name="plus" size={18} color="var(--start-muted)" />
          </span>
          <span className="pm-dial-title">Add</span>
        </button>
      </div>

      <button type="button" className="pm-customize" aria-label="Customize the start page">
        <MacIcon name="controls" size={16} color="var(--start-muted)" />
      </button>
    </div>
  );
}
