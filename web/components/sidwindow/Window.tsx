// The Sid window at its design size, 1440 × 900: the strip of tabs, the toolbar and bookmarks, the page card, the
// agent panel at the right, and over them the two pointers.

import type { RefObject } from "react";
import { SidMarkGlyph } from "./icons";
import { Panel, type PanelActions } from "./Panel";
import { Calendar } from "./pages/Calendar";
import { Flights } from "./pages/Flights";
import { Inbox, Quote, Vendor } from "./pages/Forms";
import { NewTab } from "./pages/NewTab";
import { BrandPage, Kite } from "./pages/Research";
import { Sheet } from "./pages/Sheet";
import { StayPage } from "./pages/Stays";
import { Checkout, TripPlan } from "./pages/Trip";
import { Strip } from "./Strip";
import { Bookmarks, Toolbar } from "./Toolbar";
import { activePage, activeTab, type ShowView } from "./view";

function Page({ view }: { view: ShowView }) {
  const page = activePage(view);
  switch (page) {
    case "cal":
      return <Calendar view={view} />;
    case "kite":
      return <Kite view={view} />;
    case "velora":
    case "pacewell":
    case "brisa":
      return <BrandPage view={view} brand={page} />;
    case "sheet":
      return <Sheet view={view} />;
    case "flights":
      return <Flights view={view} />;
    case "hotel":
    case "kyoto":
    case "dinner":
    case "nye":
      return <StayPage view={view} stay={page} />;
    case "itin":
      return <TripPlan view={view} />;
    case "book":
      return <Checkout view={view} />;
    case "inbox":
      return <Inbox view={view} />;
    case "quote":
      return <Quote view={view} />;
    case "vendor":
      return <Vendor view={view} />;
    default:
      return <NewTab />;
  }
}

export type PointerRefs = { sid: RefObject<HTMLDivElement | null>; you: RefObject<HTMLDivElement | null> };

export function SidWindow({ view, refs, actions }: { view: ShowView; refs: PointerRefs; actions: PanelActions }) {
  const tab = activeTab(view);
  const working = view.run?.stands === "working";
  return (
    <>
      <Strip view={view} />
      <div className="sw-surface" />
      <Toolbar view={view} />
      <Bookmarks view={view} />
      <div className="sw-pane">
        {tab.loading ? (
          <div className="sw-loading">
            <i />
          </div>
        ) : (
          <div key={tab.id + tab.page} className="sw-pagein">
            <Page view={view} />
          </div>
        )}
        {tab.page === "newtab" && working && (
          <span className="sw-startcursor" aria-hidden="true">
            <AgentCursor />
          </span>
        )}
      </div>
      <Panel view={view} actions={actions} />
      <div ref={refs.sid} className="sw-pointer" aria-hidden="true">
        <span className="sw-ripple" />
        <AgentCursor />
        <span className="sw-tag">
          <SidMarkGlyph size={16} />
          Sid
        </span>
      </div>
      <div ref={refs.you} className="sw-pointer sw-you" aria-hidden="true">
        <span className="sw-ripple" />
        <svg width="22" height="28" viewBox="0 0 22 28">
          <path d="M2 2v21l5.2-4.8 3.4 7.8 4-1.7-3.3-7.6h7.2z" fill="#000000" stroke="#FFFFFF" strokeWidth="1.8" strokeLinejoin="round" />
        </svg>
        <span className="sw-tag">You</span>
      </div>
    </>
  );
}

/** The app's own glyph for where the agent is (icons.rs, "agent-cursor"). */
function AgentCursor() {
  return (
    <svg width="26" height="26" viewBox="0 0 24 24" aria-hidden="true">
      <path
        d="M2.3 6.5C1.6 4.1 3.4 1.6 5.8 2.2L20.3 7.6C23.1 8.7 23.3 13.1 19.8 13.8C16.7 14.4 14 15.4 12.5 19.2C11.3 22.7 7.9 22.7 7.1 20.5Z"
        fill="#0064E0"
        stroke="#FFFFFF"
        strokeWidth="1.2"
      />
    </svg>
  );
}
