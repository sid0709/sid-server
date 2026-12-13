import type { ReactNode } from "react";
import { hostOf, pageOf } from "../demo";
import { PhoneIcon } from "../icons";
import type { DemoBrowser } from "../useDemoBrowser";
import SiteFav from "./SiteFav";

// The tab switcher (Tabs/TabSwitcher.swift, TabGrid.swift, TabCard.swift, TabSwitcherBars.swift): two columns of cards
// 14 pt from the sides, each a 40 pt title row over a picture of its page, the one in front ringed in the brand color,
// and the foot with Search, New tab and Done.

/** A card's picture is the page at the phone's width, scaled to the card: (402 − 2 × 14 − 12) / 2 wide. */
const THUMB_SCALE = (402 - 28 - 12) / 2 / 402;

type Props = { browser: DemoBrowser; thumb: (address: string) => ReactNode; onDone: () => void };

export default function PhoneTabs({ browser, thumb, onDone }: Props) {
  return (
    <div className="pp-switcher" role="dialog" aria-label="Tabs">
      <div className="pp-switcher-top">
        <div className="pp-segments" aria-hidden="true">
          <span data-on>Tabs {browser.tabs.length}</span>
          <span>Private 0</span>
          <span>Agent 0</span>
        </div>
        <span style={{ width: 44, height: 44, display: "flex", alignItems: "center", justifyContent: "center" }} aria-hidden="true">
          <PhoneIcon name="dots" />
        </span>
      </div>
      <div className="pp-cards">
        {browser.tabs.map((tab) => {
          const address = tab.history[tab.index];
          const page = pageOf(address);
          const host = page.kind === "start" ? "" : hostOf(address);
          const active = tab.id === browser.active.id;
          return (
            <div
              key={tab.id}
              className="pp-tabcard"
              data-active={active || undefined}
              role="button"
              tabIndex={0}
              aria-label={page.kind === "start" ? "New tab" : page.title}
              aria-pressed={active}
              onClick={() => {
                browser.select(tab.id);
                onDone();
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  browser.select(tab.id);
                  onDone();
                }
              }}
            >
              <div className="pp-cardhead">
                <SiteFav host={host} label={host} size={18} radius={6} fontSize={10} />
                <span>{page.kind === "start" ? "New tab" : page.title}</span>
              </div>
              <button
                type="button"
                className="pp-cardclose"
                aria-label={`Close ${page.title}`}
                onClick={(event) => {
                  event.stopPropagation();
                  browser.close(tab.id);
                }}
              >
                <PhoneIcon name="x" size={16} color="var(--muted)" />
              </button>
              <div className="pp-thumb" aria-hidden="true">
                <div style={{ transform: `scale(${THUMB_SCALE})` }} inert>
                  {thumb(address)}
                </div>
              </div>
            </div>
          );
        })}
      </div>
      <div className="pp-foot">
        <button type="button" className="pp-foot-button pp-glass" aria-label="Search tabs">
          <PhoneIcon name="search" size={22} color="var(--accent)" />
        </button>
        <button
          type="button"
          className="pp-fab"
          onClick={() => {
            browser.open();
            onDone();
          }}
        >
          <PhoneIcon name="plus" size={22} color="var(--on-accent)" />
          New tab
        </button>
        <button type="button" className="pp-foot-button pp-glass" onClick={onDone}>
          Done
        </button>
      </div>
    </div>
  );
}
