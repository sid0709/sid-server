// The show's window at its design size (STAGE_W × STAGE_H): the tab rail, the toolbar, the page in front, the agent
// panel, and above them Sid's cursor with its tag, the click ripple and the person's pointer, which the director moves.

import { AgentPanel } from "./AgentPanel";
import { TabRail, Toolbar } from "./Chrome";
import { SidAvatar } from "./icons";
import { Calendar } from "./pages/Calendar";
import { Flights } from "./pages/Flights";
import { NewTab } from "./pages/NewTab";
import { BrandPage, Kite } from "./pages/Research";
import { Sheet } from "./pages/Sheet";
import { StayPage } from "./pages/Stays";
import { Checkout, TripPlan } from "./pages/Trip";
import type { ShowRefs } from "./useShow";
import { activePage, type ShowView } from "./view";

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
    default:
      return <NewTab />;
  }
}

export function Stage({ view, refs, dark, reduced }: { view: ShowView; refs: ShowRefs; dark: boolean; reduced: boolean }) {
  return (
    <div
      ref={refs.root}
      className="ss"
      data-dark={dark || undefined}
      data-reduced={reduced || undefined}
      role="group"
      aria-label="Sid for Mac: the agent at work, a recorded demo"
    >
      <TabRail view={view} />
      <Toolbar view={view} />
      <div className="ss-page">
        <div key={view.active} className="ss-pagein">
          <Page view={view} />
        </div>
        {view.toast && <div className="ss-toast">{view.toast}</div>}
      </div>
      <AgentPanel view={view} reduced={reduced} />
      <div ref={refs.ripple} className="ss-rip" aria-hidden="true" />
      <div ref={refs.sid} className="ss-sid" aria-hidden="true">
        <svg width="26" height="26" viewBox="0 0 24 24">
          <path d="M5 3l14 7.6-6.3 1.7-2.8 6.2z" fill="#3D6CF5" stroke="#FFFFFF" strokeWidth="1.6" strokeLinejoin="round" />
        </svg>
        <span className="ss-sidtag">
          <SidAvatar size={18} />
          <span ref={refs.label}>Sid</span>
        </span>
      </div>
      <div ref={refs.you} className="ss-you" aria-hidden="true">
        <span>
          <svg width="26" height="26" viewBox="0 0 28 28">
            <path d="M4 3v19.4l5-4.8 3.2 7.2 3.4-1.5-3.2-7.1h7z" fill="#15110C" stroke="#FFFFFF" strokeWidth="1.7" strokeLinejoin="round" />
          </svg>
        </span>
      </div>
    </div>
  );
}
