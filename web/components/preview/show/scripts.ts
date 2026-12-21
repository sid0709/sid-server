// The three chapters of the show as timelines, cut down from the ad recordings (sid-ads, C02–C05 and C12–C15). The
// rule they keep: Sid's cursor goes to a control first, presses it, and only then does the page change. The person's
// pointer does only what a person does: type the request, and answer a card.

import type { ChapterKey } from "./missions";
import type { Scene } from "./scene";
import type { PageKind } from "./view";

async function meet(s: Scene) {
  const { k } = s;
  await k.wait(700);
  await s.ask();
  s.card(0);
  await s.approve();

  s.step(1);
  k.sid.say("Checking three calendars");
  await k.sid.to(await k.hot("cal-cb-sarah"), "left");
  await k.sid.click();
  s.set("cal", { sarah: true });
  await k.wait(380);
  await k.sid.to(await k.hot("cal-cb-david"), "left");
  await k.sid.click();
  s.set("cal", { david: true });
  await k.wait(440);
  await k.sid.to(await k.hot("cal-slot"), { fx: 0.4 });
  s.set("cal", { slot: true });
  await k.wait(420);

  s.step(2);
  k.sid.say("Preparing the invite");
  await k.sid.click();
  s.set("cal", { dlg: true });
  await k.wait(280);
  const title = await k.hot("cal-title");
  await k.sid.to(title, "left");
  s.set("cal", { title: true });
  await k.sid.glide(title, 520);
  await k.sid.to(await k.hot("cal-guests"), { fx: 0.15 });
  s.set("cal", { guests: true });
  await k.wait(360);
  await k.sid.to(await k.hot("cal-desc"), { fx: 0.15 });
  s.set("cal", { desc: true });
  await k.wait(420);
  k.sid.say("Waiting for you");
  await k.sid.to(await k.hot("cal-save"));
  s.card(2);
  await s.approve();

  s.step(3);
  k.sid.say("Saving the event");
  await k.sid.click();
  s.set("cal", { dlg: false, saved: true });
  await k.wait(520);
  await k.sid.to(await k.hot("cal-ev"));
  await k.sid.click();
  s.set("cal", { pop: true });
  await k.wait(1200);
  s.done();
  k.sid.hide();
  await k.wait(3200);
}

const BRANDS: [PageKind, string][] = [
  ["velora", "Reading Velora"],
  ["pacewell", "Reading Pacewell"],
  ["brisa", "Reading Brisa"],
];

async function research(s: Scene) {
  const { k } = s;
  await k.wait(600);
  await s.ask();

  s.open("kite");
  k.sid.say("Searching the web");
  await k.wait(260);
  const box = await k.hot("ks-box");
  await k.sid.to(box, "left");
  await k.sid.click();
  s.set("kite", { q: true });
  await k.sid.glide(box, 520);
  await k.wait(140);
  s.set("kite", { res: true });
  await k.wait(520);
  await k.sid.to(await k.hot("ks-r-0"), { fx: 0.22, fy: 0.3 });
  s.set("kite", { hover: 0 });
  await k.sid.click();

  for (let i = 0; i < BRANDS.length; i++) {
    const [page, line] = BRANDS[i];
    s.open(page);
    s.step(i + 1);
    k.sid.say(line);
    await k.wait(320);
    const quote = await k.hot("br-sel");
    if (quote) {
      await k.sid.to(quote, { fx: 0, fy: 0.3 }, 300);
      s.set(page, { sel: true });
      await k.sid.to(quote, { fx: 1, fy: 0.75 }, 820);
    }
    await k.wait(260);
  }

  s.open("sheet");
  s.step(4);
  k.sid.say("Filling in the table");
  await k.wait(260);
  await k.sid.to(await k.hot("cell-A1"));
  await k.sid.click();
  s.set("sheet", { sel: "A1", r0: true });
  await k.sid.to(await k.hot("cell-F1"), undefined, 420);
  s.set("sheet", { sel: "F1" });
  for (let r = 1; r <= 3; r++) {
    await k.sid.to(await k.hot(`cell-A${r + 1}`), undefined, 240);
    s.set("sheet", { [`r${r}`]: true, sel: `A${r + 1}` });
    await k.sid.to(await k.hot(`cell-F${r + 1}`), undefined, 320);
    s.set("sheet", { sel: `F${r + 1}` });
  }
  await k.sid.to(await k.hot("cell-A1"), undefined, 300);
  s.set("sheet", { sel: "all" });
  await k.wait(200);
  await k.sid.to(await k.hot("sh-bold"));
  await k.sid.click();
  s.set("sheet", { bold: true });
  await k.sid.to(await k.hot("sh-fill"), undefined, 240);
  await k.sid.click();
  s.set("sheet", { fill: true, sel: "head" });
  await k.wait(800);
  s.done();
  k.sid.hide();
  await k.wait(3200);
}

const STAYS: [PageKind, number, string][] = [
  ["hotel", 2, "Checking a Tokyo hotel"],
  ["kyoto", 3, "Looking at Kyoto"],
  ["dinner", 4, "Finding a dinner"],
  ["nye", 5, "Finding New Year’s Eve"],
];

async function trip(s: Scene) {
  const { k } = s;
  await k.wait(600);
  await s.ask();

  s.open("flights");
  k.sid.say("Setting up the search");
  await k.wait(320);
  await k.sid.to(await k.hot("fl-two"));
  await k.sid.click();
  s.set("flights", { two: true });
  await k.wait(520);

  s.step(1);
  k.sid.say("Searching refundable flights");
  await k.sid.to(await k.hot("fl-ref"), "left");
  await k.sid.click();
  s.set("flights", { ref: true, res: true });
  await k.wait(560);
  await k.sid.to(await k.hot("fl-sel-0"));
  await k.sid.click();
  s.set("flights", { pick: true });
  await k.wait(280);
  s.set("flights", { sum: true });
  await k.wait(560);

  for (const [page, i, line] of STAYS) {
    s.open(page);
    s.step(i);
    k.sid.say(line);
    await k.wait(260);
    await k.sid.to(await k.hot("st-free"), "left");
    s.set(page, { free: true });
    await k.wait(280);
    await k.sid.to(await k.hot("st-save"));
    await k.sid.click();
    s.set(page, { save: true });
    await k.wait(300);
  }

  s.open("itin");
  s.step(6);
  k.sid.say("Putting the days in order");
  await k.wait(240);
  for (let n = 1; n <= 8; n++) {
    s.set("itin", { n });
    await k.wait(130);
  }
  s.set("itin", { tot: true });
  await k.wait(380);
  await k.sid.to(await k.hot("tp-d-0"), { fx: 0.4 });
  await k.sid.to(await k.hot("tp-d-4"), { fx: 0.4 }, 620);
  s.set("itin", { focus: 4 });
  await k.wait(1000);

  s.open("book");
  s.card(7);
  k.sid.say("Your turn");
  await k.wait(380);
  k.sid.hide();
  await s.approve(false);
  s.set("book", { ready: true });
  await k.wait(300);
  await k.you.to(await k.hot("ck-book"), undefined, 900);
  await k.wait(380);
  await k.you.click();
  s.set("book", { booked: true });
  s.done();
  s.toast("Booked for 2. Have a wonderful trip.");
  await k.wait(2600);
  s.toast(null);
  await k.park();
  await k.wait(1400);
}

export const SCRIPTS: Record<ChapterKey, (scene: Scene) => Promise<void>> = { meet, research, trip };
