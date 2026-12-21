// What the agent is asked in each chapter of the show, and the mission it turns into: the steps the agent panel lists,
// the line under each step while it runs and once it is done, and the cards it stops on for an OK. The wording follows
// the ad recordings (sid-ads, Emily's workday and the trip); the sites are made-up ones (Daybook, Kite, Gridline,
// Skyhop), so nothing here stands for a real company's product.

export type Fav = { letter: string; bg: string; fg: string };

export const FAV = {
  mail: { letter: "P", bg: "#E8513D", fg: "#FFFFFF" },
  cal: { letter: "31", bg: "#2F6FEB", fg: "#FFFFFF" },
  docs: { letter: "S", bg: "#1F1D1A", fg: "#FFFFFF" },
  sheet: { letter: "G", bg: "#1E8E5A", fg: "#FFFFFF" },
  kite: { letter: "K", bg: "#6B4FE0", fg: "#FFFFFF" },
  velora: { letter: "V", bg: "#141414", fg: "#FFFFFF" },
  pacewell: { letter: "P", bg: "#2F5D3A", fg: "#FFFFFF" },
  brisa: { letter: "B", bg: "#C2412D", fg: "#FFFFFF" },
  skyhop: { letter: "✈", bg: "#0E7C86", fg: "#FFFFFF" },
} satisfies Record<string, Fav>;

/** One change an approval card lists, as the app's cards do: where it lands and what it is. */
export type Change = { where: string; badge: string; fav: Fav; lines: string[] };
export type BagItem = { name: string; sub: string; price: string; photo: string };

export type Card = {
  kicker: string;
  q: string;
  why: string;
  ok: string;
  no: string;
  changes?: Change[];
  bag?: { items: BagItem[]; total: string };
};

export type Step = { t: string; doing: string; done: string; site: { name: string; fav: Fav }; card?: Card };

export type Mission = {
  chip: string;
  ask: string;
  title: string;
  intro: string;
  steps: Step[];
  summary: string;
};

const daybook = { name: "Daybook", fav: FAV.cal };
const kite = { name: "Kite search", fav: FAV.kite };
const sheet = { name: "Gridline", fav: FAV.sheet };
const skyhop = { name: "Skyhop", fav: FAV.skyhop };

export type ChapterKey = "meet" | "research" | "trip";

export const MISSIONS: Record<ChapterKey, Mission> = {
  meet: {
    chip: "Book a meeting",
    ask: "Book 30 minutes this Thursday with Sarah and David for the Q1 strategy meeting, and send them the invite.",
    title: "Book the Q1 strategy meeting",
    intro: "On it. I’ll find a time that works for the three of you, and I’ll check with you before I book anything.",
    steps: [
      {
        t: "Use your Daybook key",
        doing: "Waiting for your OK",
        done: "Allowed once.",
        site: daybook,
        card: {
          kicker: "Your OK",
          q: "Can I use your Daybook key?",
          why: "To find a time and book it I need the Daybook key from your Key Vault. I use it for you; I never see what’s inside.",
          ok: "Allow once",
          no: "Not now",
          changes: [
            { where: "Key Vault", badge: "Once", fav: FAV.cal, lines: ["See when Sarah and David are free this week", "Add one event"] },
          ],
        },
      },
      { t: "Find 30 minutes on Thursday", doing: "Checking three calendars", done: "Thursday at 10:00 is free for all three of you.", site: daybook },
      {
        t: "Book the meeting",
        doing: "Preparing the invite",
        done: "Booked for Thursday at 10:00.",
        site: daybook,
        card: {
          kicker: "Your OK",
          q: "Book this meeting?",
          why: "Nothing changes until you say so.",
          ok: "Book it",
          no: "Not now",
          changes: [
            { where: "Daybook · Thursday", badge: "New event", fav: FAV.cal, lines: ["2027 Q1 Marketing Strategy", "Thu, Dec 3 · 10:00 – 10:30 AM"] },
            { where: "Invites", badge: "2 people", fav: { letter: "@", bg: "#E1E5F3", fg: "#4A5BA8" }, lines: ["Sarah Mitchell", "David Collins"] },
          ],
        },
      },
      { t: "Save and check the invite", doing: "Saving the event", done: "Sarah and David are invited.", site: daybook },
    ],
    summary: "Thursday’s meeting is booked for 10:00 with Sarah and David, and both have the invite.",
  },
  research: {
    chip: "Compare and sum up",
    ask: "Compare the holiday campaigns of Velora, Pacewell and Brisa, and put them side by side in a table.",
    title: "Compare three holiday campaigns",
    intro: "Sure. I’ll read each campaign and fill in a table you can share.",
    steps: [
      { t: "Search the three holiday campaigns", doing: "Searching the web", done: "Found all three campaign pages.", site: kite },
      { t: "Read Velora’s campaign", doing: "Reading Velora", done: "Night films on social, for new buyers.", site: { name: "Run the Night", fav: FAV.velora } },
      { t: "Read Pacewell’s campaign", doing: "Reading Pacewell", done: "Trail creators with sign-up codes.", site: { name: "Off the Map", fav: FAV.pacewell } },
      { t: "Read Brisa’s campaign", doing: "Reading Brisa", done: "Search ads and 15% off a first order.", site: { name: "Your First Mile", fav: FAV.brisa } },
      { t: "Build the comparison table", doing: "Filling in the table", done: "Three brands, six columns.", site: sheet },
    ],
    summary: "The table is in Gridline: three campaigns side by side, with where each one reaches people and what it offers.",
  },
  trip: {
    chip: "Plan a trip",
    ask: "Plan a trip for two from New York to Tokyo, Kyoto and Paris, December 24 to January 2. Refundable options first, and don’t buy anything.",
    title: "Plan our trip: Tokyo, Kyoto, Paris",
    intro: "Lovely. I’ll plan it for two travelers, put refundable options first and stop before booking anything.",
    steps: [
      { t: "Set up the search for 2 travelers", doing: "Setting up the search", done: "2 adults, Dec 24 – Jan 2.", site: skyhop },
      { t: "Find refundable flights", doing: "Searching refundable flights", done: "Three flights for two: $4,860.", site: skyhop },
      { t: "Pick a hotel in Tokyo", doing: "Checking a Tokyo hotel", done: "Shibuya, free cancellation until Dec 20.", site: skyhop },
      { t: "Find an experience in Kyoto", doing: "Looking at Kyoto", done: "Arashiyama at dawn on Dec 27.", site: skyhop },
      { t: "Find a dinner in Paris", doing: "Finding a dinner", done: "Dinner in the Marais on Dec 30.", site: skyhop },
      { t: "New Year’s Eve in Paris", doing: "Finding New Year’s Eve", done: "A Seine cruise into midnight.", site: skyhop },
      { t: "Put the days in order", doing: "Putting the days in order", done: "Ten days for two: about $9,750.", site: skyhop },
      {
        t: "Hand booking back to you",
        doing: "Your turn",
        done: "Booked by you.",
        site: skyhop,
        card: {
          kicker: "Your turn",
          q: "Your turn: book it",
          why: "Everything is ready for two travelers. Booking and paying are yours to do; I don’t book for you.",
          ok: "I’ll book it",
          no: "Not yet",
          bag: {
            items: [
              { name: "Flights · 3", sub: "JFK → HND · KIX → CDG · CDG → JFK", price: "$4,860", photo: "flight-wing" },
              { name: "Tokyo and Kyoto", sub: "Hotel, ryokan, train, a dawn walk", price: "$2,440", photo: "kyoto-bamboo" },
              { name: "Paris", sub: "Flat, dinner, New Year’s Eve cruise", price: "$2,450", photo: "paris-seine" },
            ],
            total: "$9,750",
          },
        },
      },
    ],
    summary: "Your trip for two is planned and booked by you: about $9,750, everything refundable or free to cancel.",
  },
};

export const CHAPTERS: ChapterKey[] = ["meet", "research", "trip"];

/** A photo of the show, in public/preview/show. */
export const photo = (name: string) => `/preview/show/${name}.webp`;
