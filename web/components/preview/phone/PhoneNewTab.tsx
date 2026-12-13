"use client";

import { useState } from "react";
import { hostOf } from "../demo";
import { PhoneIcon, SidMark } from "../icons";
import SiteFav from "./SiteFav";

// The new tab page (Tabs/NewTabPage.swift) as a fresh profile has it: the brand, the search pill, the seven sites the
// app seeds the grid with and the Bookmarks tile, then the "Ask Sid" and gesture cards.

const SITES: [string, string][] = [
  ["Wikipedia", "https://www.wikipedia.org/"],
  ["YouTube", "https://www.youtube.com/"],
  ["GitHub", "https://github.com/"],
  ["Reddit", "https://www.reddit.com/"],
  ["Hacker News", "https://news.ycombinator.com/"],
  ["OpenStreetMap", "https://www.openstreetmap.org/"],
  ["Internet Archive", "https://archive.org/"],
];

type Props = { onSearch: () => void; onOpen: (address: string) => void; onSid: () => void };

export default function PhoneNewTab({ onSearch, onOpen, onSid }: Props) {
  const [sidTip, setSidTip] = useState(true);
  const [gestureTip, setGestureTip] = useState(true);
  return (
    <div className="pp-ntp">
      <div className="pp-ntp-inner">
        <div className="pp-brand">
          <SidMark width={30} color="var(--brand)" />
          Sid
        </div>
        <button type="button" className="pp-search pp-glass" onClick={onSearch}>
          <PhoneIcon name="search" size={21} color="var(--muted)" />
          Search or type a web address
          <span className="pp-search-tools" aria-hidden="true">
            <span>
              <PhoneIcon name="mic" size={20} color="var(--muted)" />
            </span>
            <span>
              <PhoneIcon name="camera" size={20} color="var(--muted)" />
            </span>
          </span>
        </button>
        <div className="pp-grid">
          {SITES.map(([title, address]) => (
            <button key={title} type="button" className="pp-site" onClick={() => onOpen(address)}>
              <SiteFav host={hostOf(address)} label={title} size={58} radius={19} fontSize={23} />
              <span className="pp-site-name">{title}</span>
            </button>
          ))}
          <button type="button" className="pp-site">
            <span className="pp-fav pp-glass" style={{ width: 58, height: 58, borderRadius: 19 }}>
              <PhoneIcon name="bm" color="var(--accent)" />
            </span>
            <span className="pp-site-name">Bookmarks</span>
          </button>
        </div>
        {sidTip && (
          <div className="pp-card pp-glass" role="button" tabIndex={0} onClick={onSid} onKeyDown={(event) => event.key === "Enter" && onSid()}>
            <SidMark width={24} color="var(--brand)" style={{ marginTop: 2 }} />
            <div>
              <h4>Ask Sid</h4>
              <p>Type a question in the address bar or tap the Sid button. Press and hold the Sid button to circle part of a page.</p>
            </div>
            <button
              type="button"
              className="pp-card-close"
              aria-label="Close"
              onClick={(event) => {
                event.stopPropagation();
                setSidTip(false);
              }}
            >
              <PhoneIcon name="x" size={16} color="var(--muted)" />
            </button>
          </div>
        )}
        {gestureTip && (
          <div className="pp-card pp-glass">
            <PhoneIcon name="hand" size={26} color="var(--accent)" />
            <div>
              <h4>Faster with gestures</h4>
              <p>Swipe the address bar up for the tab list, sideways to switch tabs, from the screen edge to go back.</p>
            </div>
            <button type="button" className="pp-card-close" aria-label="Close" onClick={() => setGestureTip(false)}>
              <PhoneIcon name="x" size={16} color="var(--muted)" />
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
