// Skyhop's pages for a place to stay or a thing to do, the trip plan the agent puts in order, and the booking page it
// hands back to the person. A stay page marks its free cancellation and its Save heart as the agent reads it.

import { photo } from "../missions";
import { Icon } from "../icons";
import { flag, type ShowView } from "../view";
import { SkyhopHead } from "./Flights";

type Stay = {
  kicker: string;
  title: string;
  rating: string;
  reviews: string;
  place: string;
  shots: string[];
  about: string;
  features: [string, string][];
  price: string;
  unit: string;
  fields: [string, string][];
  guests: string;
  line: [string, string];
  free: string;
};

export const STAYS: Record<"hotel" | "kyoto" | "dinner" | "nye", Stay> = {
  hotel: {
    kicker: "Stays · Tokyo",
    title: "A room above Shibuya",
    rating: "4.86",
    reviews: "412 reviews",
    place: "Shibuya, Tokyo, Japan",
    shots: ["tokyo-room", "tokyo-skyline"],
    about: "A corner room on the fourteenth floor, five minutes’ walk from Shibuya Crossing, with a window over the city.",
    features: [
      ["Self check-in", "Check yourself in with the keypad."],
      ["Great location", "95% of guests gave it five stars."],
    ],
    price: "$420",
    unit: "night",
    fields: [
      ["CHECK-IN", "12/25/2026"],
      ["CHECKOUT", "12/28/2026"],
    ],
    guests: "2 guests",
    line: ["$420 × 3 nights", "$1,260"],
    free: "Free cancellation before Dec 20",
  },
  kyoto: {
    kicker: "Things to do · Kyoto",
    title: "Arashiyama at dawn · guided walk",
    rating: "4.92",
    reviews: "1,108 reviews",
    place: "Arashiyama, Kyoto, Japan",
    shots: ["kyoto-bamboo"],
    about: "Walk the bamboo grove before the crowds arrive, then have tea by the Katsura River with a local guide.",
    features: [
      ["3 hours", "Starts at 6:30 AM"],
      ["Small group", "Up to 8 people"],
    ],
    price: "$85",
    unit: "person",
    fields: [
      ["DATE", "Sun, Dec 27"],
      ["TIME", "6:30 AM"],
    ],
    guests: "2 adults",
    line: ["$85 × 2", "$170"],
    free: "Free cancellation up to 24 hours before",
  },
  dinner: {
    kicker: "Things to do · Paris",
    title: "Dinner in the Marais · tasting menu",
    rating: "4.81",
    reviews: "936 reviews",
    place: "Le Marais, Paris, France",
    shots: ["paris-dinner"],
    about: "Seven small courses at a corner bistro, with wine pairings picked by the sommelier.",
    features: [
      ["2½ hours", "Seating at 8:00 PM"],
      ["Wine pairing", "Included"],
    ],
    price: "$190",
    unit: "person",
    fields: [
      ["DATE", "Wed, Dec 30"],
      ["TIME", "8:00 PM"],
    ],
    guests: "2 adults",
    line: ["$190 × 2", "$380"],
    free: "Free cancellation until Dec 28",
  },
  nye: {
    kicker: "Things to do · Paris",
    title: "New Year’s Eve on the Seine · dinner cruise",
    rating: "4.89",
    reviews: "2,341 reviews",
    place: "Paris, France",
    shots: ["paris-seine", "paris-dinner"],
    about: "A river cruise into midnight, with dinner on board and the Eiffel Tower’s lights at twelve.",
    features: [
      ["4 hours", "Boarding at 9:30 PM"],
      ["Dinner on board", "Four courses"],
    ],
    price: "$450",
    unit: "for 2",
    fields: [
      ["DATE", "Thu, Dec 31"],
      ["TIME", "9:30 PM"],
    ],
    guests: "2 adults",
    line: ["Cruise for 2", "$450"],
    free: "Free cancellation until Dec 24",
  },
};

export function StayPage({ view, stay }: { view: ShowView; stay: keyof typeof STAYS }) {
  const s = STAYS[stay];
  const f = (name: string) => flag(view, stay, name);
  return (
    <div className="sky">
      <SkyhopHead />
      <div className="st-body">
        <span className="st-back">
          <Icon name="back" size={14} /> See all options
        </span>
        <div className="st-titlerow">
          <div>
            <small>{s.kicker}</small>
            <h3>{s.title}</h3>
            <span className="st-meta">
              <em>★ {s.rating}</em> {s.reviews} · {s.place}
            </span>
          </div>
          <span className="st-save" data-hot="st-save" data-on={f("save") || undefined}>
            <Icon name="heart" size={15} />
            <span>{f("save") ? "Saved" : "Save"}</span>
          </span>
        </div>
        <div className="st-shots" data-one={s.shots.length === 1 || undefined}>
          {s.shots.map((shot) => (
            // eslint-disable-next-line @next/next/no-img-element
            <img key={shot} src={photo(shot)} alt="" />
          ))}
        </div>
        <div className="st-cols">
          <div className="st-about">
            <p>{s.about}</p>
            {s.features.map(([k, v]) => (
              <div key={k} className="st-feature">
                <Icon name="check" size={15} />
                <div>
                  <b>{k}</b>
                  <span>{v}</span>
                </div>
              </div>
            ))}
          </div>
          <div className="st-box">
            <b className="st-price">
              {s.price} <small>{s.unit}</small>
            </b>
            <div className="st-fields">
              {s.fields.map(([k, v]) => (
                <span key={k}>
                  <small>{k}</small>
                  {v}
                </span>
              ))}
              <span className="st-guests">
                <small>GUESTS</small>
                {s.guests}
              </span>
            </div>
            <span className="st-reserve">Reserve</span>
            <span className="st-free" data-hot="st-free" data-on={f("free") || undefined}>
              <Icon name="check" size={13} stroke={2.6} /> {s.free}
            </span>
            <span className="st-line">
              <span>{s.line[0]}</span>
              <b>{s.line[1]}</b>
            </span>
          </div>
        </div>
      </div>
    </div>
  );
}
