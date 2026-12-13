// What the live previews browse: a few sample pages on reserved `.example` hosts, and what Sid answers about them. The
// previews load nothing from the network; any other address shows a page that says so.

export const START = "about:blank";

export type PageKind = "start" | "coffee" | "headphones" | "trip" | "elsewhere";

export type Product = { name: string; price: string; rating: number; reviews: number; note: string };

export const SAMPLE_PAGES = {
  coffee: { address: "https://coffee.example/guide/pour-over", title: "Pour-over coffee: a beginner's guide" },
  headphones: { address: "https://shop.example/headphones", title: "Noise-cancelling headphones compared" },
  trip: { address: "https://travel.example/book", title: "Book a weekend in Lisbon" },
} as const;

export const PRODUCTS: Product[] = [
  { name: "Aria Quiet 2", price: "$249", rating: 4.8, reviews: 2140, note: "Best noise cancelling under $300, 34 h battery" },
  { name: "Northwind ANC", price: "$179", rating: 4.4, reviews: 3912, note: "Light and foldable, 28 h battery" },
  { name: "Halcyon Pro", price: "$329", rating: 4.6, reviews: 860, note: "Spatial audio, slightly heavy" },
];

export const TRIP_FIELDS = [
  { id: "name", label: "Full name", fill: "Alex Kim" },
  { id: "email", label: "Email", fill: "alex@example.com" },
  { id: "dates", label: "Dates", fill: "Fri 18 – Sun 20 Dec" },
  { id: "guests", label: "Guests", fill: "2 adults" },
] as const;

/** What a page shows and is called, from its address. */
export function pageOf(address: string): { kind: PageKind; title: string } {
  if (address === START) return { kind: "start", title: "Start Page" };
  for (const [kind, page] of Object.entries(SAMPLE_PAGES)) {
    if (page.address === address) return { kind: kind as PageKind, title: page.title };
  }
  return { kind: "elsewhere", title: hostOf(address) || address };
}

export function hostOf(address: string): string {
  try {
    return new URL(address).hostname.replace(/^www\./, "");
  } catch {
    return "";
  }
}

export function pathOf(address: string): string {
  try {
    const url = new URL(address);
    return url.pathname === "/" ? "" : url.pathname;
  } catch {
    return "";
  }
}

/** What the address bar makes of what was typed: an address, a sample page named by its title, or a search. */
export function resolveInput(text: string): string {
  const typed = text.trim();
  const lower = typed.toLowerCase();
  for (const page of Object.values(SAMPLE_PAGES)) {
    if (lower.length >= 3 && (page.title.toLowerCase().includes(lower) || page.address.includes(lower))) return page.address;
  }
  if (/^[a-z]+:\/\//i.test(typed)) return typed;
  if (/^[\w-]+(\.[\w-]+)+(\/\S*)?$/.test(typed)) return `https://${typed}`;
  return searchAddress(typed);
}

/** A search for `text` with Sid's default engine. */
export function searchAddress(text: string): string {
  return `https://www.google.com/search?q=${encodeURIComponent(text.trim())}`;
}

/** The words of a search address, or null for any other address. */
export function searchWords(address: string): string | null {
  try {
    const url = new URL(address);
    return url.hostname === "www.google.com" && url.pathname === "/search" ? url.searchParams.get("q") : null;
  } catch {
    return null;
  }
}

/** The suggestions under the address bar while `text` is typed: the sample pages that match, then a search for it. */
export function suggestionsFor(text: string): { address: string; title: string; search: boolean }[] {
  const typed = text.trim().toLowerCase();
  const pages = Object.values(SAMPLE_PAGES)
    .filter((page) => !typed || page.title.toLowerCase().includes(typed) || page.address.includes(typed))
    .map((page) => ({ address: page.address, title: page.title, search: false }));
  const search = typed ? [{ address: searchAddress(text), title: text.trim(), search: true }] : [];
  return [...pages, ...search].slice(0, 5);
}

// What Sid says. In the apps a model answers; here the answers are written out, and anything else gets an honest note.

export type Goal = "best" | "fill" | "summary" | "history" | "other";

export const MAC_SUGGESTIONS: { goal: Goal; icon: string; text: string }[] = [
  { goal: "best", icon: "star", text: "Find the best-reviewed option on this page and explain why." },
  { goal: "fill", icon: "compose", text: "Fill in this form with placeholder details and stop before submitting." },
  { goal: "summary", icon: "document", text: "Summarize the key facts on this page." },
];

export const HISTORY_SUGGESTION = "Find a page you visited before: start with @history";

export function goalOf(text: string): Goal {
  const typed = text.toLowerCase();
  if (typed.startsWith("@history")) return "history";
  const known = MAC_SUGGESTIONS.find((suggestion) => suggestion.text.toLowerCase() === typed);
  if (known) return known.goal;
  if (/summar|key facts|tl;?dr|3-line/.test(typed)) return "summary";
  if (/best|review|recommend|which (one|should)/.test(typed)) return "best";
  if (/fill|form|book/.test(typed)) return "fill";
  return "other";
}

export type Script = { steps: string[]; reply: string[]; fills?: boolean };

export function scriptFor(goal: Goal, kind: PageKind, text: string): Script {
  const sample = "Open one of the sample tabs (the coffee guide, the headphones or the Lisbon booking) and ask again.";
  switch (goal) {
    case "summary":
      if (kind === "coffee")
        return {
          steps: ["Reading the page", "Picking out the facts"],
          reply: [
            "The key facts on this page:",
            "• Use 15 g of coffee for 250 g of water (1:16).",
            "• Grind medium-fine, like table salt, and heat the water to 93–96 °C.",
            "• Bloom with 40 g of water for 30–45 s, then pour slowly in circles.",
            "• The whole brew should take about 3 minutes.",
          ],
        };
      if (kind === "headphones")
        return {
          steps: ["Reading the page", "Comparing 3 products"],
          reply: [
            "The page compares three pairs of noise-cancelling headphones:",
            "• Aria Quiet 2, $249, rated 4.8 by 2,140 people.",
            "• Northwind ANC, $179, rated 4.4 by 3,912 people.",
            "• Halcyon Pro, $329, rated 4.6 by 860 people.",
          ],
        };
      if (kind === "trip")
        return {
          steps: ["Reading the page"],
          reply: [
            "It is a booking form for a weekend in Lisbon:",
            "• Two nights at Casa Alfama, $186 a night, breakfast included.",
            "• It asks for your name, email, dates and the number of guests.",
            "• Free cancellation until 48 hours before arrival.",
          ],
        };
      return { steps: ["Reading the page"], reply: ["There is no page in this tab yet.", sample] };
    case "best":
      if (kind === "headphones")
        return {
          steps: ["Reading the page", "Comparing ratings and review counts"],
          reply: [
            "Aria Quiet 2 is the best-reviewed option: 4.8 stars from 2,140 reviews.",
            "Northwind ANC has more reviews (3,912) but a lower score (4.4), and Halcyon Pro scores 4.6 from only 860.",
            "Reviewers single out the Aria's noise cancelling and 34-hour battery, and it costs $80 less than the Halcyon.",
          ],
        };
      return { steps: ["Reading the page"], reply: ["I don't see options to compare on this page.", sample] };
    case "fill":
      if (kind === "trip")
        return {
          steps: ["Reading the form", "Filling in 4 fields"],
          reply: [
            "I filled in the form with placeholder details and stopped before “Book now”.",
            "Check the dates and guests, then press it yourself when it looks right.",
          ],
          fills: true,
        };
      return { steps: ["Reading the page"], reply: ["There is no form on this page.", sample] };
    case "history":
      return {
        steps: ["Searching your history"],
        reply: [
          "Pages you visited recently:",
          "• Pour-over coffee: a beginner's guide, coffee.example",
          "• Noise-cancelling headphones compared, shop.example",
          "• Book a weekend in Lisbon, travel.example",
        ],
      };
    default:
      return {
        steps: ["Reading the page"],
        reply: [
          `This is a live preview of Sid on the web, so I can only act on its sample pages. In Sid, I would work in this tab on: “${text.trim()}”.`,
          "Download Sid to try it on any site.",
        ],
      };
  }
}

/** The iPhone sheet's "3-line summary" of a page, as `sid_answer_intro` introduces it. */
export function phoneSummary(kind: PageKind): string[] {
  if (kind === "start" || kind === "elsewhere") return [];
  return scriptFor("summary", kind, "").reply.slice(1, 4).map((line) => line.replace(/^• /, ""));
}
