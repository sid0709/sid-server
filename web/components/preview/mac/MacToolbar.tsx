"use client";

import { useState, type KeyboardEvent } from "react";
import { hostOf, pageOf, pathOf, resolveInput, START, suggestionsFor } from "../demo";
import { MacIcon, SidMark } from "../icons";
import type { DemoBrowser } from "../useDemoBrowser";

// The toolbar (toolbar.rs, toolbar/address.rs, toolbar/trailing.rs): Back, Forward and Reload, the address pill in the
// middle as wide as toolbar.rs works it out, and the default buttons at the end (Agent, extensions, shields, profile,
// menu). Typing in the pill opens the list under it (chrome/popup/toolbar/suggestions.rs).

const NAVIGATION = 3 * 36 - 2;
const TRAILING = 4 * 36 - 2 + 2 + 80;

/** The pill's width for a page column `pageWidth` wide (`toolbar::render`). */
export function addressWidth(pageWidth: number): number {
  const inner = pageWidth - 12 - 14 - 16;
  const available = Math.max(50, inner - NAVIGATION - TRAILING);
  const centered = inner - 2 * Math.max(NAVIGATION, TRAILING);
  return Math.min(Math.min(640, Math.max(320, centered)), available);
}

type Props = {
  browser: DemoBrowser;
  pageWidth: number;
  windowWidth: number;
  sidebarWidth: number;
  sidebarOpen: boolean;
  bookmarked: boolean;
  onBookmark: () => void;
  onAsk: (question?: string) => void;
  /** The Agent button: Sid's Full Agent over the whole window (window/panes.rs `show_full_agent`). */
  onAgent: () => void;
};

type Row = { glyph: string; label: string; run: () => void };

export default function MacToolbar(props: Props) {
  const { browser, pageWidth, windowWidth, sidebarWidth, sidebarOpen, bookmarked, onBookmark, onAsk, onAgent } = props;
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState("");
  const [selected, setSelected] = useState<number | null>(null);
  const address = browser.address;
  const start = address === START;
  const tab = browser.active;

  const stop = () => {
    setEditing(false);
    setSelected(null);
  };
  const go = (to: string) => {
    browser.navigate(to);
    stop();
  };
  const typed = text.trim();
  const rows: Row[] = typed
    ? [
        ...suggestionsFor(text).map((item) => ({
          glyph: item.search ? "search" : "history",
          label: item.title,
          run: () => go(item.address),
        })),
        { glyph: "sid-mark", label: `Ask Sid: ${typed}`, run: () => (stop(), onAsk(typed)) },
      ]
    : [];

  const key = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (!rows.length) return;
      const step = event.key === "ArrowDown" ? 1 : -1;
      setSelected((now) => (now === null ? (step > 0 ? 0 : rows.length - 1) : (now + step + rows.length) % rows.length));
    } else if (event.key === "Enter" && typed) {
      if (selected !== null && rows[selected]) rows[selected].run();
      else go(resolveInput(text));
    } else if (event.key === "Escape") {
      stop();
      event.currentTarget.blur();
    }
  };

  const host = hostOf(address);
  const path = pathOf(address);
  const width = addressWidth(pageWidth);
  const canBack = tab.index > 0;
  const canForward = tab.index < tab.history.length - 1;
  const blocking = !start && pageOf(address).kind !== "elsewhere";

  return (
    <div className="pm-toolbar">
      <div className="pm-side">
        <button type="button" className="pm-round" style={{ width: 34, height: 34 }} disabled={!canBack} onClick={browser.back} aria-label="Back">
          <MacIcon name="back" size={15} color={canBack ? "var(--ink)" : "var(--subtle)"} />
        </button>
        <button type="button" className="pm-round" style={{ width: 34, height: 34 }} disabled={!canForward} onClick={browser.forward} aria-label="Forward">
          <MacIcon name="forward" size={15} color={canForward ? "var(--ink)" : "var(--subtle)"} />
        </button>
        <button type="button" className="pm-round" style={{ width: 34, height: 34 }} onClick={browser.reload} aria-label={tab.loading ? "Stop" : "Reload"}>
          <MacIcon name={tab.loading ? "close" : "reload"} size={15} />
        </button>
      </div>

      <div className="pm-pill" data-editing={editing || undefined} style={{ width, paddingRight: sidebarOpen ? 9 : 5, transition: "width 0.26s ease" }}>
        {editing ? (
          <span className="pm-round" style={{ width: 32, height: 32, background: "none" }}>
            <MacIcon name="search" size={14} />
          </span>
        ) : (
          <button type="button" className="pm-round" style={{ width: 32, height: 32 }} aria-label="Site settings">
            <MacIcon name={start ? "home" : "controls"} size={15} />
          </button>
        )}
        {editing ? (
          <input
            className="pm-input"
            autoFocus
            value={text}
            placeholder="Search or enter address"
            aria-label="Address and search bar"
            onChange={(event) => {
              setText(event.target.value);
              setSelected(null);
            }}
            onFocus={(event) => event.target.select()}
            onKeyDown={key}
            onBlur={() => setTimeout(stop, 120)}
          />
        ) : (
          <div
            className="pm-label"
            role="button"
            tabIndex={0}
            aria-label="Edit the address"
            onClick={() => {
              setText(start ? "" : address);
              setEditing(true);
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                setText(start ? "" : address);
                setEditing(true);
              }
            }}
          >
            <b>{start ? "Start Page" : host || address}</b>
            {!start && path && <span>{path}</span>}
          </div>
        )}
        {!editing && !start && width >= 215 && (
          <>
            <button type="button" className="pm-round" style={{ width: 30, height: 30 }} aria-label="Copy the address" onClick={() => navigator.clipboard?.writeText(address).catch(() => {})}>
              <MacIcon name="link" size={15} />
            </button>
            <button type="button" className="pm-round" style={{ width: 30, height: 30 }} aria-label={bookmarked ? "Remove bookmark" : "Bookmark this page"} aria-pressed={bookmarked} onClick={onBookmark}>
              <MacIcon name={bookmarked ? "star-fill" : "star"} size={14} color={bookmarked ? "var(--accent)" : "var(--ink)"} />
            </button>
          </>
        )}
        <button type="button" className="pm-ask" data-hidden={sidebarOpen || undefined} tabIndex={sidebarOpen ? -1 : 0} onClick={() => onAsk()}>
          <SidMark width={14.9} color="#ffffff" />
          Ask
          <small>⌘K</small>
        </button>
      </div>

      <div className="pm-side end">
        <button type="button" className="pm-agent" onClick={onAgent}>
          <MacIcon name="bolt" size={14} />
          Agent
        </button>
        <button type="button" className="pm-round" style={{ width: 34, height: 34 }} aria-label="Extensions">
          <MacIcon name="extension" size={17} />
        </button>
        <button
          type="button"
          className="pm-round"
          style={{ width: 34, height: 34 }}
          aria-label={blocking ? "Ads and trackers are blocked on this site" : "Ads and trackers are not blocked here"}
          title={blocking ? "Ads and trackers are blocked on this site" : "Ads and trackers are not blocked here"}
        >
          <MacIcon name={blocking ? "checkmark-shield" : "shield-slash"} size={17} color={blocking ? "var(--ink)" : "var(--tertiary)"} />
        </button>
        <button type="button" className="pm-round" style={{ width: 34, height: 34 }} aria-label="Profile">
          <span className="pm-ring">
            <i />
          </span>
        </button>
        <button type="button" className="pm-round" style={{ width: 34, height: 34 }} aria-label="Menu">
          <MacIcon name="menu" size={20} />
        </button>
      </div>

      {editing && rows.length > 0 && (
        <div className="pm-suggest" role="listbox" style={{ left: (windowWidth - sidebarWidth - 320) / 2, top: 100 }}>
          {rows.map((row, index) => (
            <button
              key={row.label + index}
              type="button"
              role="option"
              aria-selected={selected === index}
              className="pm-row"
              data-selected={selected === index || undefined}
              onMouseDown={(event) => event.preventDefault()}
              onClick={row.run}
            >
              {row.glyph === "sid-mark" ? (
                <SidMark width={13.2} color="var(--muted)" style={{ margin: "0 1.4px" }} />
              ) : (
                <MacIcon name={row.glyph} size={16} color="var(--muted)" />
              )}
              <span>{row.label}</span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
