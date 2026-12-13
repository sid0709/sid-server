"use client";

import { useState } from "react";
import DemoPage from "../DemoPage";
import { pageOf, SAMPLE_PAGES, START } from "../demo";
import { useDemoBrowser } from "../useDemoBrowser";
import PhoneBars from "./PhoneBars";
import PhoneFrame from "./PhoneFrame";
import PhoneNewTab from "./PhoneNewTab";
import PhoneSheet from "./PhoneSheet";
import PhoneTabs from "./PhoneTabs";

// Sid for iPhone at its defaults (Browser/BrowserView.swift): the page under the status bar, the bars at the foot, the
// tab switcher from the tab count, and Sid's sheet from Sid's button.

const nothing = () => {};

/** What a tab's card shows: its page at the phone's width, not answering touches. */
function thumb(address: string) {
  const page = pageOf(address);
  return page.kind === "start" ? (
    <PhoneNewTab onSearch={nothing} onOpen={nothing} onSid={nothing} />
  ) : (
    <DemoPage kind={page.kind} address={address} filled={0} onOpen={nothing} />
  );
}

/** What the phone shows first: the page, the tab switcher over it, or Sid's sheet over it. */
export type PhoneView = "page" | "tabs" | "sid";

/** `active` is the tab it starts on (0 is the new tab, 1 the coffee guide, 2 the headphones). */
export default function PhoneBrowser({ dark, active = 0, view = "page" }: { dark: boolean; active?: number; view?: PhoneView }) {
  const browser = useDemoBrowser([START, SAMPLE_PAGES.coffee.address, SAMPLE_PAGES.headphones.address], active);
  const [editing, setEditing] = useState(false);
  const [tabs, setTabs] = useState(view === "tabs");
  const [sid, setSid] = useState(view === "sid");
  const address = browser.address;
  const page = pageOf(address);
  // The sample sites are light, so the status bar over them is dark; over Sid's own screens it follows the theme.
  const status = page.kind === "start" || tabs ? undefined : "#0b0f16";

  return (
    <PhoneFrame dark={dark} status={status}>
      <div className="pp-page">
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
          onTabs={() => {
            setEditing(false);
            setSid(false);
            setTabs(true);
          }}
        />
      )}
      {tabs && <PhoneTabs browser={browser} thumb={thumb} onDone={() => setTabs(false)} />}
      {sid && !tabs && (
        <PhoneSheet key={browser.active.id} kind={page.kind} address={address} title={page.title} onClose={() => setSid(false)} />
      )}
    </PhoneFrame>
  );
}
