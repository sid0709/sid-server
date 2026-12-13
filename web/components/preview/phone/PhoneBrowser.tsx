"use client";

import { useRef, useState } from "react";
import DemoPage from "../DemoPage";
import { type PageKind, pageOf, phoneSummary, SAMPLE_PAGES, START } from "../demo";
import { useDemoBrowser } from "../useDemoBrowser";
import PhoneBars from "./PhoneBars";
import PhoneFrame from "./PhoneFrame";
import PhoneLasso, { lassoAnswer } from "./PhoneLasso";
import PhoneNewTab from "./PhoneNewTab";
import PhoneSheet from "./PhoneSheet";
import PhoneSidMenu from "./PhoneSidMenu";
import PhoneTabs from "./PhoneTabs";

// Sid for iPhone at its defaults (Browser/BrowserView.swift): the page under the status bar, the bars at the foot, the
// tab switcher from the tab count, and Sid's sheet from Sid's button.

const nothing = () => {};

/** The summary the quick menu asks for: the same written lines as the sheet's chip. */
function summaryOf(kind: PageKind, title: string): string[] {
  const points = phoneSummary(kind);
  return points.length ? [`Here is “${title}” in short.`, ...points] : ["There isn't much text here to summarize."];
}

/** What a tab's card shows: its page at the phone's width, not answering touches. */
function thumb(address: string) {
  const page = pageOf(address);
  return page.kind === "start" ? (
    <PhoneNewTab onSearch={nothing} onOpen={nothing} onSid={nothing} />
  ) : (
    <DemoPage kind={page.kind} address={address} filled={0} onOpen={nothing} />
  );
}

/** What the phone shows first: the page, the tab switcher over it, Sid's sheet, or the lasso drawing itself. */
export type PhoneView = "page" | "tabs" | "sid" | "lasso";

/** `active` is the tab it starts on (0 is the new tab, 1 the coffee guide, 2 the headphones). */
export default function PhoneBrowser({ dark, active = 0, view = "page" }: { dark: boolean; active?: number; view?: PhoneView }) {
  const browser = useDemoBrowser([START, SAMPLE_PAGES.coffee.address, SAMPLE_PAGES.headphones.address], active);
  const [editing, setEditing] = useState(false);
  const [tabs, setTabs] = useState(view === "tabs");
  const [sid, setSid] = useState(view === "sid");
  const [lasso, setLasso] = useState(view === "lasso");
  const [menu, setMenu] = useState(false);
  const [sheet, setSheet] = useState<{ start?: { question: string; lines: string[] }; picked?: string; id: number }>({ id: 0 });
  const pageRef = useRef<HTMLDivElement>(null);
  const openSheet = (with_: { start?: { question: string; lines: string[] }; picked?: string }) => {
    setLasso(false);
    setSheet((now) => ({ ...with_, id: now.id + 1 }));
    setSid(true);
  };
  const startLasso = () => {
    setSid(false);
    setEditing(false);
    setLasso(true);
  };
  const address = browser.address;
  const page = pageOf(address);
  // The sample sites are light, so the status bar over them is dark; over Sid's own screens it follows the theme.
  const status = page.kind === "start" || tabs ? undefined : "#0b0f16";

  return (
    <PhoneFrame dark={dark} status={status}>
      <div className="pp-page" ref={pageRef}>
        {page.kind === "start" ? (
          <PhoneNewTab key={browser.active.id} onSearch={() => setEditing(true)} onOpen={browser.navigate} onSid={() => setSid(true)} />
        ) : (
          <DemoPage kind={page.kind} address={address} filled={0} onOpen={browser.navigate} />
        )}
      </div>
      {!tabs && (
        <PhoneBars
          browser={browser}
          editing={editing}
          sidOpen={sid}
          onEditing={setEditing}
          onSid={() => setSid((open) => !open)}
          onSidMenu={() => setMenu(true)}
          onTabs={() => {
            setEditing(false);
            setSid(false);
            setTabs(true);
          }}
        />
      )}
      {tabs && <PhoneTabs browser={browser} thumb={thumb} onDone={() => setTabs(false)} />}
      {lasso && !tabs && (
        <PhoneLasso
          key={browser.active.id}
          page={pageRef}
          demo={view === "lasso"}
          onCancel={() => setLasso(false)}
          onExplain={(text) => openSheet({ start: { question: "Explain this", lines: lassoAnswer(text, false) } })}
          onSummary={(text) => openSheet({ start: { question: "Summarize this in 3 lines", lines: lassoAnswer(text, true) } })}
          onAsk={(text) => openSheet({ picked: text })}
        />
      )}
      {sid && !tabs && (
        <PhoneSheet
          key={`${browser.active.id}-${sheet.id}`}
          kind={page.kind}
          address={address}
          title={page.title}
          start={sheet.start}
          picked={sheet.picked}
          onLasso={startLasso}
          onClose={() => {
            setSid(false);
            setSheet((now) => ({ id: now.id }));
          }}
        />
      )}
      {menu && !tabs && (
        <PhoneSidMenu
          onPage={page.kind !== "start"}
          onLasso={startLasso}
          onSummary={() => openSheet({ start: { question: "Summarize this page in 3 lines", lines: summaryOf(page.kind, page.title) } })}
          onVoice={() => openSheet({})}
          onNewTab={() => browser.open()}
          onClose={() => setMenu(false)}
        />
      )}
    </PhoneFrame>
  );
}
