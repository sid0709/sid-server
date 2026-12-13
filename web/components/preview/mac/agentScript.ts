// What the Full Agent preview does with what is typed into its command bar. Telling an order from a chat follows
// crates/agent-home/src/logic.rs (`classify`, `ORDER_VERBS`); the chat replies are the app's own lines. A mission runs as
// the app's live missions show (home/live.rs: "Browser mission", "Getting started", "Analyzing", "Working · on your
// mission"), with steps written for the preview's sample sites: nothing here opens a real page.

export type Step = { text: string; ms: number };

export type MissionScript = {
  title: string;
  steps: Step[];
  /** A question the mission stops on (status "Needs you"), and what it does once answered. */
  ask?: { text: string; yes: string; no: string; after: Step[] };
  result: string;
  ack: string;
};

const ORDER_VERBS = [
  "book", "reserve", "order", "buy", "purchase", "get me", "find", "schedule", "set up", "remind", "send", "email",
  "reply", "draft", "pay", "cancel", "plan", "arrange", "call", "reschedule", "compare", "track", "organize", "organise",
  "hire", "rent", "move", "renew", "need a", "look for", "search",
];

const QUESTION_STARTS = ["what", "who", "how", "why", "when", "is", "are", "do", "can you tell"];

const word = (text: string, needle: string) => new RegExp(`(^|[^a-z0-9])${needle}([^a-z0-9]|$)`).test(text);

/** `classify`: an order has an order verb and is not a question that only asks. */
export function isOrder(text: string): boolean {
  const t = text.trim().toLowerCase();
  if (!t) return false;
  const verb = ORDER_VERBS.some((needle) => word(t, needle));
  const question =
    QUESTION_STARTS.some((start) => word(t.slice(0, start.length + 1), start) && t.startsWith(start)) &&
    t.endsWith("?") &&
    !["book", "buy", "order", "send", "reserve"].some((needle) => word(t, needle));
  return verb && !question;
}

/** The app's reply when what was typed is a chat, not an order (`chat_reply`). */
export function chatReply(text: string): string {
  const t = text.trim().toLowerCase();
  if (["hi", "hello", "hey", "good morning", "good afternoon", "good evening"].some((greeting) => word(t, greeting) && t.startsWith(greeting))) {
    return "Hi 👋 Just chatting — no mission started. Start with a verb like “book…”, “find…” or “remind me…” and I’ll turn it into one.";
  }
  return "Sounds like a chat, not an order — so I won’t start anything. Want me to act on it? Say “book…”, “find…” or “send…”.";
}

/** The orders the preview offers to try, one per sample site. */
export const SUGGESTED = [
  "Book the Lisbon weekend on travel.example",
  "Find the best-rated noise-cancelling headphones",
  "Plan a pour-over coffee setup under $150",
];

const short = (text: string) => {
  const clean = text.trim().replace(/\s+/g, " ");
  return clean.length > 54 ? `${clean.slice(0, 52)}…` : clean;
};

export function missionFor(order: string): MissionScript {
  const t = order.toLowerCase();
  const title = short(order.charAt(0).toUpperCase() + order.slice(1));
  if (/(lisbon|trip|travel|flight|hotel|weekend)/.test(t)) {
    return {
      title,
      ack: "On it. I’ll do this as a mission: watch it on the right, and I’ll ask before anything is paid.",
      steps: [
        { text: "Getting started", ms: 900 },
        { text: "Opening travel.example in a tab of its own", ms: 1500 },
        { text: "Filling name, email, dates and guests", ms: 1900 },
        { text: "Checking the stay for Fri 18 – Sun 20 Dec", ms: 1700 },
      ],
      ask: {
        text: "Book the Lisbon stay for €412 with your saved card?",
        yes: "Book it",
        no: "Not now",
        after: [
          { text: "Booking the stay", ms: 1400 },
          { text: "Adding the trip to your calendar", ms: 1100 },
        ],
      },
      result: "Booked: Lisbon, Fri 18 – Sun 20 Dec, 2 adults, €412. The confirmation went to alex@example.com and the trip is in your calendar.",
    };
  }
  if (/(headphone|earbud|noise)/.test(t)) {
    return {
      title,
      ack: "On it — a mission on the right. I’ll compare the reviews and come back with one pick.",
      steps: [
        { text: "Getting started", ms: 900 },
        { text: "Opening shop.example’s headphones", ms: 1400 },
        { text: "Reading 3 products and their ratings", ms: 1900 },
        { text: "Checking prices and noise cancelling", ms: 1500 },
      ],
      result: "Best rated: Aria Quiet 2, 4.8★ from 2,140 reviews, $249: the best noise cancelling under $300. Lighter and cheaper: Northwind ANC, 4.4★, $179.",
    };
  }
  if (/(coffee|pour-over|pour over|kettle|grinder)/.test(t)) {
    return {
      title,
      ack: "On it. A mission on the right: I’ll read the guide and put a list together.",
      steps: [
        { text: "Getting started", ms: 900 },
        { text: "Reading coffee.example’s pour-over guide", ms: 1600 },
        { text: "Picking a dripper, kettle and grinder", ms: 1700 },
        { text: "Totalling the list", ms: 1100 },
      ],
      result: "A 02 dripper ($24), a gooseneck kettle ($49) and a burr grinder ($69): $142 in all, with the guide’s 1:16 ratio.",
    };
  }
  return {
    title,
    ack: "On it — this is a mission now. In Sid it works in real tabs you can watch; here it runs on sample pages.",
    steps: [
      { text: "Getting started", ms: 900 },
      { text: "Working out the steps", ms: 1500 },
      { text: "Opening the pages it needs", ms: 1600 },
      { text: "Doing the steps and checking each one", ms: 1800 },
    ],
    result: "Done in the preview. In Sid, this mission would have worked in your browser tabs and asked before anything you have to approve.",
  };
}
