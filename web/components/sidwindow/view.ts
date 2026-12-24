// What the window holds at one moment: its tabs, the page in front and the marks set on it, what is typed in the
// agent's composer, and the run as the agent panel shows it. The errands change it one beat at a time.

import { FAV, type ErrandKey, type Fav } from "./missions";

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
  | "book"
  | "inbox"
  | "quote"
  | "vendor";

export type Tab = { id: string; page: PageKind; byAgent: boolean; loading?: boolean };

export type StepState = "todo" | "now" | "done";

/** How the run stands, in the words of the app's run card. */
export type Stands = "working" | "leave" | "taken" | "done" | "stopped";

export type Run = {
  stands: Stands;
  steps: StepState[];
  /** What the agent last said under the step it is on. */
  said: string;
  /** What it is doing right now. */
  now: string;
  seconds: number;
  cost: number;
  /** The steps of an ended run are folded until asked for. */
  open: boolean;
};

export type Flag = string | number | boolean;

export type ShowView = {
  errand: ErrandKey;
  tabs: Tab[];
  active: string;
  /** Marks on the pages, such as `"cal:sarah": true`: what the agent has already done to them. */
  flags: Record<string, Flag>;
  draft: string;
  typing: boolean;
  sent: boolean;
  run: Run | null;
  /** The question of the permission card, while the run waits at it. */
  permission: string | null;
  reply: string | null;
};

/** Each page's tab title, address and site icon, as the strip and the address draw them. */
export const PAGES: Record<PageKind, { title: string; host: string; path: string; fav: Fav | null }> = {
  newtab: { title: "New Tab", host: "", path: "", fav: null },
  cal: { title: "Week of Nov 29 – Daybook", host: "daybook.example", path: "/week/2026-11-29", fav: FAV.cal },
  kite: { title: "holiday campaigns – Kite", host: "kite.example", path: "/search", fav: FAV.kite },
  velora: { title: "Run the Night | Velora", host: "velora.example", path: "/holiday", fav: FAV.velora },
  pacewell: { title: "Off the Map | Pacewell", host: "pacewell.example", path: "/off-the-map", fav: FAV.pacewell },
  brisa: { title: "Your First Mile | Brisa", host: "brisa.example", path: "/first-mile", fav: FAV.brisa },
  sheet: { title: "Holiday campaigns – Gridline", host: "gridline.example", path: "/s/holiday-campaigns", fav: FAV.sheet },
  flights: { title: "New York to Tokyo – Skyhop", host: "skyhop.example", path: "/flights/JFK-HND", fav: FAV.skyhop },
  hotel: { title: "A room above Shibuya – Skyhop", host: "skyhop.example", path: "/stays/shibuya-14f", fav: FAV.skyhop },
  kyoto: { title: "Arashiyama at dawn – Skyhop", host: "skyhop.example", path: "/things-to-do/arashiyama", fav: FAV.skyhop },
  dinner: { title: "Dinner in the Marais – Skyhop", host: "skyhop.example", path: "/things-to-do/marais", fav: FAV.skyhop },
  nye: { title: "New Year’s Eve on the Seine – Skyhop", host: "skyhop.example", path: "/things-to-do/seine", fav: FAV.skyhop },
  itin: { title: "Tokyo, Kyoto, Paris – Skyhop", host: "skyhop.example", path: "/trips/tokyo-kyoto-paris", fav: FAV.skyhop },
  book: { title: "Review and book – Skyhop", host: "skyhop.example", path: "/checkout", fav: FAV.skyhop },
  inbox: { title: "Re: Printing quote – Pigeon Mail", host: "mail.example", path: "/inbox/quote-a", fav: FAV.mail },
  quote: { title: "quote_b.pdf", host: "files.example", path: "/quotes/quote_b.pdf", fav: FAV.docs },
  vendor: { title: "New vendor request – Northbeam", host: "northbeam.example", path: "/requests/new", fav: FAV.north },
};

/** The window as each errand opens: the tabs the person already had. */
export function opening(errand: ErrandKey): ShowView {
  const pages: PageKind[] =
    errand === "meet" ? ["newtab", "cal"] : errand === "form" ? ["inbox", "quote", "vendor"] : ["newtab"];
  const tabs: Tab[] = pages.map((page, i) => ({ id: `t${i}`, page, byAgent: false }));
  return {
    errand,
    tabs,
    active: tabs[tabs.length - 1].id,
    flags: {},
    draft: "",
    typing: false,
    sent: false,
    run: null,
    permission: null,
    reply: null,
  };
}

export const activeTab = (view: ShowView): Tab => view.tabs.find((tab) => tab.id === view.active) ?? view.tabs[0];

export const activePage = (view: ShowView): PageKind => activeTab(view)?.page ?? "newtab";

/** The flag `name` of `page`, e.g. `flag(view, "cal", "sarah")`. */
export const flag = (view: ShowView, page: PageKind, name: string): Flag | undefined => view.flags[`${page}:${name}`];
