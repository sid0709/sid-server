// What the show's window holds at one moment: its tabs, the page in front and the marks the director has set on it,
// what is typed in the agent's composer, and how far the mission has got. The chapters change it a beat at a time.

import { FAV, type ChapterKey, type Fav } from "./missions";

export type PageKind =
  | "newtab"
  | "cal"
  | "kite"
  | "velora"
  | "pacewell"
  | "brisa"
  | "sheet"
  | "flights"
  | "hotel"
  | "kyoto"
  | "dinner"
  | "nye"
  | "itin"
  | "book";

export type Tab = { id: string; page: PageKind; byAgent: boolean };

export type StepState = "todo" | "run" | "wait" | "done";

export type MissionView = { st: StepState[]; state: "running" | "waiting" | "done" };

export type Flag = string | number | boolean;

export type ShowView = {
  chapter: ChapterKey;
  tabs: Tab[];
  active: string;
  /** Marks on the pages, such as `"cal:sarah": true`: what the agent has already done to them. */
  flags: Record<string, Flag>;
  draft: string;
  asked: boolean;
  mission: MissionView | null;
  toast: string | null;
};

/** Each page's tab title, address and site icon, as the toolbar and the tab list draw them. */
export const PAGES: Record<PageKind, { title: string; url: string; fav: Fav | null }> = {
  newtab: { title: "New Tab", url: "", fav: null },
  cal: { title: "Week of Nov 29 – Daybook", url: "daybook.example/week/2026-11-29", fav: FAV.cal },
  kite: { title: "velora pacewell brisa holiday campaign – Kite", url: "kite.example/search?q=velora+pacewell+brisa", fav: FAV.kite },
  velora: { title: "Run the Night | Velora", url: "velora.example/holiday", fav: FAV.velora },
  pacewell: { title: "Off the Map | Pacewell", url: "pacewell.example/off-the-map", fav: FAV.pacewell },
  brisa: { title: "Your First Mile | Brisa", url: "brisa.example/first-mile", fav: FAV.brisa },
  sheet: { title: "Holiday campaigns compared – Gridline", url: "gridline.example/s/holiday-campaigns", fav: FAV.sheet },
  flights: { title: "New York to Tokyo · 2 adults – Skyhop", url: "skyhop.example/flights/JFK-HND", fav: FAV.skyhop },
  hotel: { title: "A room above Shibuya – Skyhop", url: "skyhop.example/stays/shibuya-14f", fav: FAV.skyhop },
  kyoto: { title: "Arashiyama at dawn · guided walk – Skyhop", url: "skyhop.example/things-to-do/arashiyama-dawn", fav: FAV.skyhop },
  dinner: { title: "Dinner in the Marais · tasting menu – Skyhop", url: "skyhop.example/things-to-do/marais-dinner", fav: FAV.skyhop },
  nye: { title: "New Year’s Eve on the Seine – Skyhop", url: "skyhop.example/things-to-do/seine-new-years-eve", fav: FAV.skyhop },
  itin: { title: "Tokyo, Kyoto, Paris · Trip plan – Skyhop", url: "skyhop.example/trips/tokyo-kyoto-paris", fav: FAV.skyhop },
  book: { title: "Review and book – Skyhop", url: "skyhop.example/checkout", fav: FAV.skyhop },
};

/** The window as each chapter opens: a new tab, plus the calendar the person already had open for the meeting. */
export function opening(chapter: ChapterKey): ShowView {
  const tabs: Tab[] = [{ id: "t0", page: "newtab", byAgent: false }];
  if (chapter === "meet") tabs.push({ id: "t1", page: "cal", byAgent: false });
  return {
    chapter,
    tabs,
    active: tabs[tabs.length - 1].id,
    flags: {},
    draft: "",
    asked: false,
    mission: null,
    toast: null,
  };
}

export const activePage = (view: ShowView): PageKind =>
  view.tabs.find((tab) => tab.id === view.active)?.page ?? "newtab";

/** The flag `name` of `page`, e.g. `flag(view, "cal", "sarah")`. */
export const flag = (view: ShowView, page: PageKind, name: string): Flag | undefined => view.flags[`${page}:${name}`];
