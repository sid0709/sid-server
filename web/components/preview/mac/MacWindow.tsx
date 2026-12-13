"use client";

import { useRef, useState } from "react";
import DemoPage from "../DemoPage";
import MacFullAgent from "./MacFullAgent";
import { pageOf, SAMPLE_PAGES, START } from "../demo";
import { useDemoBrowser } from "../useDemoBrowser";
import MacSidebar from "./MacSidebar";
import MacStartPage from "./MacStartPage";
import MacTabStrip from "./MacTabStrip";
import MacToolbar from "./MacToolbar";
import SiteIcon from "./SiteIcon";

// Sid for Mac at its defaults: tabs across the top, the toolbar, the bookmarks bar and the page, with the agent panel
// on the right when Ask opens it (window/view.rs). 1280 × 800, scaled by the section that holds it.

const WIDTH = 1280;
/** The agent panel's width in a window this wide (`Sidebar::expanded_width`). */
const SIDEBAR = Math.min(Math.min(Math.max(WIDTH - 320, 296), 388), WIDTH * 0.65);

export default function MacWindow({ dark }: { dark: boolean }) {
  const browser = useDemoBrowser([START, SAMPLE_PAGES.coffee.address, SAMPLE_PAGES.headphones.address, SAMPLE_PAGES.trip.address]);
  const [sidebar, setSidebar] = useState(false);
  const [fullAgent, setFullAgent] = useState(false);
  const [asked, setAsked] = useState<{ id: number; text: string } | null>(null);
  const [bookmarks, setBookmarks] = useState<string[]>([SAMPLE_PAGES.coffee.address, SAMPLE_PAGES.headphones.address]);
  const [filled, setFilled] = useState<Record<number, number>>({});
  const askCount = useRef(0);

  // The panel slides in over 0.26 s as the app's does (a width transition); the page column narrows with it.
  const shown = sidebar ? 1 : 0;
  const address = browser.address;
  const page = pageOf(address);
  const pageWidth = WIDTH - SIDEBAR * shown;
  const bookmarked = bookmarks.includes(address);
  const ask = (question?: string) => {
    setSidebar(true);
    if (question) setAsked({ id: ++askCount.current, text: question });
  };

  return (
    <div className="pm" data-light={!dark || undefined} role="group" aria-label="Sid for Mac, a live preview">
      <div className="pm-column">
        <MacTabStrip browser={browser} width={pageWidth} dark={dark} />
        <MacToolbar
          browser={browser}
          pageWidth={pageWidth}
          windowWidth={WIDTH}
          sidebarWidth={SIDEBAR * shown}
          sidebarOpen={sidebar}
          bookmarked={bookmarked}
          onBookmark={() => setBookmarks((list) => (bookmarked ? list.filter((item) => item !== address) : [...list, address]))}
          onAsk={ask}
          onAgent={() => setFullAgent(true)}
        />
        <div className="pm-bookmarks">
          {bookmarks.length === 0 && <span className="pm-bookmarks-empty">Use the star in the address bar to bookmark a page</span>}
          {bookmarks.map((item) => (
            <button key={item} type="button" className="pm-chip" onClick={() => browser.navigate(item)}>
              <SiteIcon address={item} size={14} dark={dark} />
              <span style={{ overflow: "hidden", textOverflow: "ellipsis" }}>{pageOf(item).title}</span>
            </button>
          ))}
        </div>
        <div className="pm-viewport">
          {browser.active.loading && <div className="pm-progress" aria-hidden="true" />}
          {page.kind === "start" ? (
            <MacStartPage key={browser.active.id} width={pageWidth - 18} dark={dark} onOpen={browser.navigate} onAsk={() => ask()} />
          ) : (
            <DemoPage kind={page.kind} address={address} filled={filled[browser.active.id] ?? 0} onOpen={browser.navigate} />
          )}
        </div>
      </div>
      <MacSidebar
        width={SIDEBAR}
        shown={shown}
        address={address}
        page={page.kind}
        dark={dark}
        asked={asked}
        onFill={(fields) => setFilled((map) => ({ ...map, [browser.active.id]: fields }))}
        onClose={() => setSidebar(false)}
      />
      {fullAgent && <MacFullAgent dark={dark} onBrowser={() => setFullAgent(false)} />}
    </div>
  );
}
