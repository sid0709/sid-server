// Kite, a made-up search engine, and the three made-up brands' campaign pages the agent reads: a hero photo, the
// campaign in a few lines, and the sentence the agent selects as it reads.

import { FAV, photo, type Fav } from "../missions";
import { FavBadge, Icon } from "../icons";
import { flag, type ShowView } from "../view";

const RESULTS = [
  {
    fav: FAV.velora,
    site: "Velora",
    url: "velora.example › holiday",
    title: "Run the Night | Velora holiday 2026",
    text: "Velora’s holiday films follow runners through the city after dark. New buyers get free returns until January 31.",
  },
  {
    fav: FAV.pacewell,
    site: "Pacewell",
    url: "pacewell.example › off-the-map",
    title: "Off the Map | Pacewell",
    text: "Trail creators share their winter routes, each with a sign-up code for 20% off a first pair.",
  },
  {
    fav: FAV.brisa,
    site: "Brisa",
    url: "brisa.example › first-mile",
    title: "Your First Mile | Brisa",
    text: "15% off a first order, found through search ads and a welcome email for new runners.",
  },
];

export function Kite({ view }: { view: ShowView }) {
  const f = (name: string) => flag(view, "kite", name);
  return (
    <div className="kite">
      <div className="kite-head">
        <span className="kite-logo">
          <i />
          Kite
        </span>
        <div className="kite-box" data-hot="ks-box">
          <Icon name="search" size={17} />
          {f("q") ? (
            <span className="kite-q">
              <span>{f("q")}</span>
              {!f("res") && <i className="sw-caret" />}
            </span>
          ) : (
            <span className="kite-ph">Search the web</span>
          )}
        </div>
      </div>
      <div className="kite-tabs">
        <span data-on>All</span>
        <span>News</span>
        <span>Images</span>
        <span>Videos</span>
        <span>Shopping</span>
      </div>
      {f("res") ? (
        <div className="kite-results">
          <small>About 1,240,000 results (0.31 seconds)</small>
          {RESULTS.map((r, i) => (
            <div key={r.site} className="kite-r" data-hot={`ks-r-${i}`} data-hover={f("hover") === i || undefined}>
              <div className="kite-site">
                <FavBadge fav={r.fav} size={26} />
                <div>
                  <b>{r.site}</b>
                  <span>{r.url}</span>
                </div>
              </div>
              <span className="kite-link">{r.title}</span>
              <p>{r.text}</p>
            </div>
          ))}
        </div>
      ) : (
        <div className="kite-blank" />
      )}
    </div>
  );
}

type Brand = {
  fav: Fav;
  name: string;
  nav: string[];
  shot: string;
  kicker: string;
  headline: string;
  lead: string;
  quote: string;
  rest: string;
  facts: [string, string][];
  accent: string;
};

const BRANDS: Record<"velora" | "pacewell" | "brisa", Brand> = {
  velora: {
    fav: FAV.velora,
    name: "VELORA",
    nav: ["Men", "Women", "Run", "Holiday"],
    shot: "",
    kicker: "Holiday 2026",
    headline: "Run the Night",
    lead: "Four short films follow runners through the city after dark, from the first frost to New Year’s Eve.",
    quote: "The films run on social video and are aimed at people buying their first Velora pair, who get free returns until January 31.",
    rest: "Each film ends on the shoe it was shot in.",
    facts: [
      ["Channel", "Social video"],
      ["Audience", "New buyers"],
      ["Offer", "Free returns"],
    ],
    accent: "#141414",
  },
  pacewell: {
    fav: FAV.pacewell,
    name: "Pacewell",
    nav: ["Trail", "Road", "Apparel", "Off the Map"],
    shot: "",
    kicker: "Winter campaign",
    headline: "Off the Map",
    lead: "Twelve trail creators share the routes they run in winter, mapped and ready to download.",
    quote: "Every creator has a sign-up code: new members get 20% off a first pair, and Pacewell sees which routes bring them in.",
    rest: "The routes stay up all season.",
    facts: [
      ["Channel", "Creators"],
      ["Audience", "Trail runners"],
      ["Offer", "20% sign-up code"],
    ],
    accent: "#2F5D3A",
  },
  brisa: {
    fav: FAV.brisa,
    name: "brisa",
    nav: ["Shoes", "Clothing", "Stories", "First Mile"],
    shot: "brisa-track",
    kicker: "For new runners",
    headline: "Your First Mile",
    lead: "A simple start for people who have never run before: one shoe, one plan, one mile.",
    quote: "Search ads bring new runners to a guide, and a welcome email gives them 15% off a first order.",
    rest: "The plan takes four weeks.",
    facts: [
      ["Channel", "Search ads"],
      ["Audience", "First-time runners"],
      ["Offer", "15% off a first order"],
    ],
    accent: "#C2412D",
  },
};

export function BrandPage({ view, brand }: { view: ShowView; brand: keyof typeof BRANDS }) {
  const b = BRANDS[brand];
  const selected = !!flag(view, brand, "sel");
  return (
    <div className="bp" style={{ ["--brand" as string]: b.accent }}>
      <div className="bp-head">
        <span className="bp-name">{b.name}</span>
        {b.nav.map((item, i) => (
          <span key={item} data-on={i === b.nav.length - 1 || undefined}>
            {item}
          </span>
        ))}
        <Icon name="search" size={17} />
      </div>
      <div className="bp-hero">
        {brand === "brisa" ? (
          // eslint-disable-next-line @next/next/no-img-element
          <img src={photo(b.shot)} alt="" />
        ) : (
          <span className={`bp-art bp-art-${brand}`} aria-hidden="true" />
        )}
        <div>
          <small>{b.kicker}</small>
          <h3>{b.headline}</h3>
        </div>
      </div>
      <div className="bp-copy">
        <p>
          {b.lead}{" "}
          <span className="bp-quote" data-hot="br-sel" data-on={selected || undefined}>
            {b.quote}
          </span>{" "}
          {b.rest}
        </p>
        <div className="bp-facts">
          {b.facts.map(([k, v]) => (
            <span key={k}>
              <small>{k}</small>
              {v}
            </span>
          ))}
        </div>
      </div>
    </div>
  );
}
