"use client";

import { useRef, useState, type KeyboardEvent } from "react";
import { hostOf, pageOf, resolveInput, START, suggestionsFor } from "../demo";
import { PhoneIcon, SidMark } from "../icons";
import type { DemoBrowser } from "../useDemoBrowser";

// The bars at the foot of the phone (Browser/PhoneBars.swift, AddressBar.swift, AddressEditor.swift, PhoneChrome.swift):
// the closed address pill with Sid's button beside it, or the row for typing an address, and the toolbar with Back,
// Forward, New tab, the tab count and the menu.

type Props = {
  browser: DemoBrowser;
  editing: boolean;
  sidOpen: boolean;
  onEditing: (editing: boolean) => void;
  onSid: () => void;
  /** A long press on Sid's button: its quick menu (SidButton.swift). */
  onSidMenu: () => void;
  onTabs: () => void;
};

export default function PhoneBars({ browser, editing, sidOpen, onEditing, onSid, onSidMenu, onTabs }: Props) {
  const press = useRef<{ timer?: ReturnType<typeof setTimeout>; long: boolean }>({ long: false });
  const [text, setText] = useState("");
  const address = browser.address;
  const start = address === START;
  const host = start ? "" : hostOf(address) || address;
  const shielded = !start && pageOf(address).kind !== "elsewhere";
  const tab = browser.active;

  const go = (to: string) => {
    browser.navigate(to);
    setText("");
    onEditing(false);
  };
  const key = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter" && text.trim()) go(resolveInput(text));
    if (event.key === "Escape") onEditing(false);
  };
  const suggestions = editing && text.trim() ? suggestionsFor(text) : [];

  return (
    <div className="pp-bottom">
      {suggestions.length > 0 && (
        <div className="pp-suggest pp-glass" role="listbox">
          {suggestions.map((item) => (
            <button key={item.address + item.title} type="button" role="option" aria-selected={false} onMouseDown={(event) => event.preventDefault()} onClick={() => go(item.address)}>
              <PhoneIcon name={item.search ? "search" : "clock"} size={20} color="var(--muted)" />
              <span>{item.title}</span>
            </button>
          ))}
        </div>
      )}
      <div className="pp-row">
        {editing ? (
          <>
            <div className="pp-edit pp-glass">
              <PhoneIcon name="search" size={20} color="var(--muted)" />
              <input
                autoFocus
                value={text}
                onChange={(event) => setText(event.target.value)}
                onKeyDown={key}
                enterKeyHint="go"
                placeholder="Search or type a web address"
                aria-label="Address"
              />
              {text && (
                <button type="button" aria-label="Clear address" onClick={() => setText("")} style={{ width: 40, height: 40, display: "flex", alignItems: "center", justifyContent: "center" }}>
                  <PhoneIcon name="x" size={18} color="var(--muted)" />
                </button>
              )}
            </div>
            <button type="button" className="pp-cancel" onClick={() => onEditing(false)}>
              Cancel
            </button>
          </>
        ) : (
          <>
            <div className="pp-pill pp-glass">
              <button type="button" className="pp-pill-end" aria-label={start ? "Search" : "Connection security"} onClick={() => start && onEditing(true)}>
                <PhoneIcon name={start ? "search" : shielded ? "shield" : "lock"} size={20} color={shielded ? "var(--accent)" : "var(--muted)"} />
              </button>
              <button
                type="button"
                className="pp-host"
                data-empty={!host || undefined}
                onClick={() => {
                  setText(start ? "" : address);
                  onEditing(true);
                }}
                aria-label="Address"
              >
                {host || "Search or type a web address"}
              </button>
              {(host || tab.loading) && (
                <button type="button" className="pp-pill-end" aria-label={tab.loading ? "Stop" : "Reload"} onClick={browser.reload}>
                  <PhoneIcon name={tab.loading ? "x" : "reload"} size={20} color="var(--muted)" />
                </button>
              )}
              {tab.loading && <span className="pp-progress" key={address} aria-hidden="true" />}
            </div>
            <button
              type="button"
              className="pp-sid pp-glass"
              data-open={sidOpen || undefined}
              aria-label="Sid (press and hold for more)"
              aria-pressed={sidOpen}
              onPointerDown={() => {
                press.current.long = false;
                press.current.timer = setTimeout(() => {
                  press.current.long = true;
                  onSidMenu();
                }, 450);
              }}
              onPointerUp={() => clearTimeout(press.current.timer)}
              onPointerLeave={() => clearTimeout(press.current.timer)}
              onContextMenu={(event) => {
                event.preventDefault();
                clearTimeout(press.current.timer);
                press.current.long = true;
                onSidMenu();
              }}
              onClick={() => {
                if (!press.current.long) onSid();
                press.current.long = false;
              }}
            >
              <SidMark width={19} color="var(--brand)" />
            </button>
          </>
        )}
      </div>
      {!editing && (
        <div className="pp-toolbar pp-glass">
          <button type="button" className="pp-tool" data-dimmed={tab.index === 0 || undefined} aria-label="Back" onClick={browser.back}>
            <PhoneIcon name="back" />
          </button>
          <button type="button" className="pp-tool" data-dimmed={tab.index >= tab.history.length - 1 || undefined} aria-label="Forward" onClick={browser.forward}>
            <PhoneIcon name="fwd" />
          </button>
          <button type="button" className="pp-tool" aria-label="New tab" onClick={() => browser.open()}>
            <PhoneIcon name="plus" />
          </button>
          <button type="button" className="pp-tool" aria-label={`${browser.tabs.length} tabs`} onClick={onTabs}>
            <span className="pp-tabbox">{browser.tabs.length > 99 ? "99+" : browser.tabs.length}</span>
          </button>
          <button type="button" className="pp-tool" aria-label="Menu">
            <PhoneIcon name="dots" />
          </button>
        </div>
      )}
    </div>
  );
}
