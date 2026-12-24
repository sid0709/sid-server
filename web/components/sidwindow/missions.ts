// The four errands: what the person asks, the plan the run card shows, what the agent answers, and the site icons.
// Every site, person and brand is made up (Daybook, Kite, Gridline, Skyhop, Northbeam, Pigeon Mail).

export type Fav = { letter: string; bg: string; fg: string };

export const FAV = {
  mail: { letter: "P", bg: "#E8513D", fg: "#FFFFFF" },
  cal: { letter: "31", bg: "#2F6FEB", fg: "#FFFFFF" },
  docs: { letter: "Q", bg: "#B42318", fg: "#FFFFFF" },
  sheet: { letter: "G", bg: "#1E8E5A", fg: "#FFFFFF" },
  kite: { letter: "K", bg: "#6B4FE0", fg: "#FFFFFF" },
  velora: { letter: "V", bg: "#141414", fg: "#FFFFFF" },
  pacewell: { letter: "P", bg: "#2F5D3A", fg: "#FFFFFF" },
  brisa: { letter: "B", bg: "#C2412D", fg: "#FFFFFF" },
  skyhop: { letter: "S", bg: "#0E7C86", fg: "#FFFFFF" },
  north: { letter: "N", bg: "#33415C", fg: "#FFFFFF" },
} satisfies Record<string, Fav>;

export type ErrandKey = "meet" | "research" | "trip" | "form";

export type Errand = {
  key: ErrandKey;
  chip: string;
  ask: string;
  steps: string[];
  reply: string;
  /** What a finished run of this kind counts, for the still frame and the ticker. */
  seconds: number;
  cost: number;
};

export const ERRANDS: Record<ErrandKey, Errand> = {
  meet: {
    key: "meet",
    chip: "Book a meeting",
    ask: "Book 30 minutes this Thursday with Sarah and David for the Q1 strategy meeting, and send them the invite.",
    steps: ["Find 30 minutes on Thursday", "Fill in the invite", "Send it", "Check both guests are on it"],
    reply: "Booked: Thursday, December 3, 10:00 to 10:30, in the Glass room. Sarah and David have the invite.",
    seconds: 42,
    cost: 0.012,
  },
  research: {
    key: "research",
    chip: "Compare campaigns",
    ask: "Compare the holiday campaigns of Velora, Pacewell and Brisa, and put them side by side in a table.",
    steps: ["Find the three campaign pages", "Read Velora", "Read Pacewell", "Read Brisa", "Build the table"],
    reply: "The table is in Gridline: channel, audience, offer and reach for Velora, Pacewell and Brisa, side by side.",
    seconds: 71,
    cost: 0.021,
  },
  trip: {
    key: "trip",
    chip: "Plan a trip",
    ask: "Plan a trip for two from New York to Tokyo, Kyoto and Paris, December 24 to January 2. Refundable first, and don’t buy anything.",
    steps: ["Find refundable flights", "Pick a hotel in Tokyo", "Plan Kyoto and Paris", "Put the days in order", "Stop before booking"],
    reply: "Ten days for two, about $9,750, everything refundable or free to cancel. The checkout is filled in; booking and paying are yours.",
    seconds: 148,
    cost: 0.044,
  },
  form: {
    key: "form",
    chip: "Fill a form",
    ask: "Compare the two quotes, attach the lower PDF, and fill the vendor total.",
    steps: ["Read both quotes", "Attach the lower PDF", "Fill the vendor total"],
    reply: "quote_b.pdf is lower: $4,280.00 (page 2) against $4,910.00 in the email. It is attached and the amount is filled. I did not submit the form.",
    seconds: 36,
    cost: 0.009,
  },
};

export const ERRAND_KEYS: ErrandKey[] = ["meet", "research", "trip", "form"];

/** A photo of the errands, in public/preview/show. */
export const photo = (name: string) => `/preview/show/${name}.webp`;
