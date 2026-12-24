// The four errands as timelines. The rule they keep: the pointer reaches a control, presses it, and only then does
// the page change; a click that sends waits for a yes.

import type { Control } from "./kit";
import type { ErrandKey } from "./missions";
import type { Scene } from "./scene";
import type { PageKind } from "./view";

async function meet(s: Scene, control: Control) {
  const { k } = s;
  await k.wait(900);
  await s.ask();

  s.step(0, "I’ll check both colleagues’ calendars for a free half hour.", "Clicking Sarah Mitchell");
  await k.sid.to(await k.hot("cal-cb-sarah"), "left");
  await k.sid.click();
  s.set("cal", { sarah: true });
  await k.wait(500);
  s.now("Clicking David Collins");
  await k.sid.to(await k.hot("cal-cb-david"), "left");
  await k.sid.click();
  s.set("cal", { david: true });
  await k.wait(650);
  s.now("Looking for a gap on Thursday");
  await k.sid.to(await k.hot("cal-slot"), { fx: 0.45, fy: 0.5 });
  await k.wait(380);
  await k.sid.click();
  s.set("cal", { slot: true, dlg: true });

  s.step(1, "Thursday at 10:00 is free for all three of you.", "Typing the title");
  await k.wait(420);
  await k.sid.to(await k.hot("cal-title"), "left");
  await k.sid.click();
  s.set("cal", { focus: "title" });
  await s.type("cal", "title", "2027 Q1 Marketing Strategy");
  await k.wait(220);
  s.now("Adding guests");
  await k.sid.to(await k.hot("cal-guests"), { fx: 0.3, fy: 0.5 });
  await k.sid.click();
  s.set("cal", { focus: "guests" });
  await s.type("cal", "who", "Sarah", 60);
  await k.wait(260);
  s.set("cal", { who: "", guests: 1 });
  await k.wait(200);
  await s.type("cal", "who", "David", 60);
  await k.wait(260);
  s.set("cal", { who: "", guests: 2 });
  await k.wait(260);
  s.now("Writing the agenda");
  await k.sid.to(await k.hot("cal-desc"), { fx: 0.2, fy: 0.5 });
  await k.sid.click();
  s.set("cal", { focus: "desc" });
  await s.type("cal", "desc", "Agenda: the three holiday campaigns and proposals for Q1.", 20);
  await k.wait(380);

  s.step(2, "The invite is ready. Saving it sends it to Sarah and David.", "Moving to Save");
  s.set("cal", { focus: "" });
  await k.sid.to(await k.hot("cal-save"));
  const allowed = await s.permit("May the run send or submit on your behalf (“Save”)? Answer yes or no.", control);
  if (!allowed) {
    s.finish("I did not save it. The invite is filled in and waiting, if you want to send it yourself.", 2);
    k.sid.hide();
    return;
  }
  s.now("Clicking Save");
  await k.sid.to(await k.hot("cal-save"));
  await k.sid.click();
  s.set("cal", { dlg: false, saved: true });
  await k.wait(800);
  s.step(3, "Saved. Opening the event to check the guests.", "Clicking the event");
  await k.sid.to(await k.hot("cal-ev"));
  await k.sid.click();
  s.set("cal", { pop: true });
  await k.wait(1400);
  s.finish();
  k.sid.hide();
}

const BRANDS: [PageKind, string, string][] = [
  ["velora", "Reading Velora", "Night films on social video, for new buyers."],
  ["pacewell", "Reading Pacewell", "Trail creators with sign-up codes."],
  ["brisa", "Reading Brisa", "Search ads and 15% off a first order."],
];

async function research(s: Scene) {
  const { k } = s;
  await k.wait(700);
  await s.ask();

  s.step(0, "", "Searching the web");
  await s.open("kite");
  const box = await k.hot("ks-box");
  await k.sid.to(box, { fx: 0.2, fy: 0.5 });
  await k.sid.click();
  await s.type("kite", "q", "velora pacewell brisa holiday campaign", 30);
  await k.wait(260);
  s.set("kite", { res: true });
  await k.wait(700);
  s.now("Reading the results");
  await k.sid.to(await k.hot("ks-r-0"), { fx: 0.2, fy: 0.3 });
  await k.sid.click();

  for (let i = 0; i < BRANDS.length; i++) {
    const [page, now, found] = BRANDS[i];
    s.step(i + 1, i ? BRANDS[i - 1][2] : "All three campaign pages found.", now);
    await s.open(page);
    const quote = await k.hot("br-sel");
    s.set(page, { sel: true });
    await k.sid.glide(quote, 900);
    await k.wait(280);
    if (i === BRANDS.length - 1) s.now(found);
  }

  s.step(4, BRANDS[2][2], "Filling in the table");
  await s.open("sheet");
  await k.sid.to(await k.hot("cell-A1"));
  await k.sid.click();
  s.set("sheet", { sel: "A1", r0: true });
  await k.wait(240);
  for (let r = 1; r <= 3; r++) {
    await k.sid.to(await k.hot(`cell-A${r + 1}`), undefined, 320);
    await k.sid.click();
    s.set("sheet", { [`r${r}`]: true, sel: `A${r + 1}` });
    await k.wait(300);
    await k.sid.to(await k.hot(`cell-F${r + 1}`), undefined, 420);
    s.set("sheet", { sel: `F${r + 1}` });
  }
  s.now("Formatting the header");
  await k.sid.to(await k.hot("cell-A1"), undefined, 380);
  s.set("sheet", { sel: "head" });
  await k.sid.to(await k.hot("sh-bold"));
  await k.sid.click();
  s.set("sheet", { bold: true });
  await k.sid.to(await k.hot("sh-fill"), undefined, 300);
  await k.sid.click();
  s.set("sheet", { fill: true });
  await k.wait(900);
  s.finish();
  k.sid.hide();
}

const STAYS: [PageKind, string][] = [
  ["kyoto", "Looking at Kyoto"],
  ["dinner", "Finding a dinner"],
  ["nye", "Finding New Year’s Eve"],
];

async function trip(s: Scene) {
  const { k } = s;
  await k.wait(700);
  await s.ask();

  s.step(0, "", "Opening flights");
  await s.open("flights");
  await k.sid.to(await k.hot("fl-two"));
  await k.sid.click();
  s.set("flights", { two: true });
  await k.wait(520);
  s.now("Choosing refundable fares");
  await k.sid.to(await k.hot("fl-ref"), "left");
  await k.sid.click();
  s.set("flights", { ref: true, res: true });
  await k.wait(800);
  await k.sid.to(await k.hot("fl-sel-0"));
  await k.sid.click();
  s.set("flights", { pick: true });
  await k.wait(320);
  s.set("flights", { sum: true });
  await k.wait(600);

  s.step(1, "Three flights for two: $4,860.", "Checking a Tokyo hotel");
  await s.open("hotel");
  await k.sid.to(await k.hot("st-free"), "left");
  s.set("hotel", { free: true });
  await k.wait(300);
  await k.sid.to(await k.hot("st-save"));
  await k.sid.click();
  s.set("hotel", { save: true });
  await k.wait(400);

  for (const [page, now] of STAYS) {
    s.step(2, "A room above Shibuya, free to cancel.", now);
    await s.open(page);
    await k.sid.to(await k.hot("st-save"));
    await k.sid.click();
    s.set(page, { save: true });
    await k.wait(380);
  }

  s.step(3, "Kyoto at dawn, a dinner in the Marais and a cruise on the Seine.", "Putting the days in order");
  await s.open("itin");
  for (let n = 1; n <= 8; n++) {
    s.set("itin", { n });
    await k.wait(170);
  }
  s.set("itin", { tot: true });
  await k.wait(500);
  await k.sid.to(await k.hot("tp-d-0"), { fx: 0.4, fy: 0.5 });
  await k.sid.to(await k.hot("tp-d-4"), { fx: 0.4, fy: 0.5 }, 800);
  s.set("itin", { focus: 4 });
  await k.wait(600);

  s.step(4, "Booking and paying are yours to do.", "Opening the checkout");
  await s.open("book");
  await k.wait(900);
  s.finish();
  k.sid.hide();
}

async function form(s: Scene) {
  const { k } = s;
  await k.wait(900);
  await s.ask();

  s.step(0, "One quote is in an email, one in a PDF.", "Reading the email thread");
  await s.open("inbox");
  await k.wait(300);
  s.set("inbox", { sel: true });
  await k.sid.glide(await k.hot("ml-total"), 600);
  await k.wait(600);
  s.now("Reading quote_b.pdf, page 2");
  await s.open("quote");
  await k.sid.to(await k.hot("pdf-page"));
  await k.sid.click();
  s.set("quote", { page: 2 });
  await k.wait(500);
  s.set("quote", { sel: true });
  await k.sid.glide(await k.hot("pdf-total"), 600);
  await k.wait(500);

  s.step(1, "quote_b.pdf is lower: $4,280.00 against $4,910.00.", "Attaching quote_b.pdf");
  await s.open("vendor");
  await k.sid.to(await k.hot("vr-file"), { fx: 0.18, fy: 0.5 });
  await k.sid.click();
  await k.wait(350);
  s.set("vendor", { file: true });
  await k.wait(600);
  s.step(2, "The PDF is attached.", "Typing the amount");
  await k.sid.to(await k.hot("vr-amount"), { fx: 0.2, fy: 0.5 });
  await k.sid.click();
  s.set("vendor", { focus: "amount" });
  await s.type("vendor", "amount", "$4,280.00", 80);
  await k.wait(700);
  s.set("vendor", { focus: "" });
  s.finish();
  k.sid.hide();
}

export const SCRIPTS: Record<ErrandKey, (scene: Scene, control: Control) => Promise<void>> = { meet, research, trip, form };
