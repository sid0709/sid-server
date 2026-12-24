// The trip plan the agent puts in order, day by day with what each part costs and how it can be cancelled, and the
// booking page it hands back: the person books and pays, never the agent.

import { photo } from "../missions";
import { Icon } from "../icons";
import { flag, type ShowView } from "../view";
import { SkyhopHead } from "./Flights";

export const DAYS = [
  { date: "Dec 24", dow: "Thu", title: "JFK 12:25 PM → HND 4:40 PM next day", sub: "14h 15m · Polaris Air · window seats", cost: "$2,140", cancel: "Refundable", shot: "flight-wing" },
  { date: "Dec 25–27", dow: "Fri–Sun", title: "Tokyo · A room above Shibuya, 3 nights", sub: "Shibuya Crossing, Meiji Shrine, an izakaya dinner", cost: "$1,260", cancel: "Free cancellation until Dec 20", shot: "tokyo-room" },
  { date: "Dec 27", dow: "Sun", title: "Kyoto · Arashiyama at dawn", sub: "The bamboo grove, then tea by the Katsura River", cost: "$170", cancel: "Free cancellation", shot: "kyoto-bamboo" },
  { date: "Dec 27–29", dow: "Sun–Tue", title: "Kyoto · A ryokan by the river, 2 nights", sub: "Kaiseki dinner, the bullet train from Tokyo", cost: "$1,010", cancel: "Free cancellation until Dec 22", shot: "tokyo-skyline" },
  { date: "Dec 29", dow: "Tue", title: "KIX 10:30 AM → CDG 4:55 PM", sub: "14h 25m · Meridian", cost: "$1,690", cancel: "Refundable", shot: "flight-wing" },
  { date: "Dec 29–Jan 2", dow: "Tue–Sat", title: "Paris · A flat by the Canal Saint-Martin, dinner in the Marais", sub: "4 nights, and the tasting menu on Dec 30", cost: "$2,000", cancel: "Free cancellation until Dec 22", shot: "paris-dinner" },
  { date: "Dec 31", dow: "Thu", title: "New Year’s Eve on the Seine", sub: "A dinner cruise into midnight", cost: "$450", cancel: "Free cancellation until Dec 24", shot: "paris-seine" },
  { date: "Jan 2", dow: "Sat", title: "CDG 1:15 PM → JFK 3:40 PM", sub: "8h 25m · Northwind", cost: "$1,030", cancel: "Refundable", shot: "flight-wing" },
];

export function TripPlan({ view }: { view: ShowView }) {
  const f = (name: string) => flag(view, "itin", name);
  const shown = Number(f("n") ?? 0);
  return (
    <div className="sky">
      <SkyhopHead />
      <div className="tp-body">
        <small className="tp-kicker">Trip plan</small>
        <h3>Tokyo, Kyoto, Paris</h3>
        <span className="tp-meta">2 travelers · Dec 24 – Jan 2 · everything refundable or free to cancel</span>
        <div className="tp-days">
          {DAYS.slice(0, shown).map((day, i) => (
            <div key={day.date + day.title} className="tp-day ss-rise" data-hot={`tp-d-${i}`} data-on={f("focus") === i || undefined}>
              <span className="tp-date">
                <b>{day.date}</b>
                {day.dow}
              </span>
              {/* eslint-disable-next-line @next/next/no-img-element */}
              <img src={photo(day.shot)} alt="" />
              <div>
                <b>{day.title}</b>
                <span>{day.sub}</span>
              </div>
              <span className="tp-cost">
                <b>{day.cost}</b>
                <em>{day.cancel}</em>
              </span>
            </div>
          ))}
        </div>
        {f("tot") && (
          <div className="tp-total ss-rise">
            <span>About, for 2</span>
            <b>$9,750</b>
          </div>
        )}
      </div>
    </div>
  );
}

const PARTS = [
  { name: "Flights · 3", sub: "JFK → HND · KIX → CDG · CDG → JFK", shot: "flight-wing" },
  { name: "Tokyo and Kyoto", sub: "Hotel, ryokan, train, a dawn walk", shot: "kyoto-bamboo" },
  { name: "Paris", sub: "Flat, dinner, New Year’s Eve cruise", shot: "paris-seine" },
];

export function Checkout({ view }: { view: ShowView }) {
  const booked = !!flag(view, "book", "booked");
  return (
    <div className="sky">
      <SkyhopHead />
      <div className="ck-body">
        <span className="ck-secure">
          <Icon name="lock" size={14} /> Secure booking
        </span>
        <h3>Review your trip</h3>
        <div className="ck-banner" data-on={booked || undefined}>
          <span className="ck-badge">{booked ? <Icon name="check" size={18} stroke={3} /> : <Icon name="calendar" size={17} />}</span>
          <div>
            <b>{booked ? "You’re going." : "Ready when you are."}</b>
            <span>Tokyo, Kyoto, Paris for 2 · Dec 24 – Jan 2</span>
          </div>
        </div>
        <div className="ck-cols">
          <div className="ck-parts">
            <b>Your trip</b>
            {PARTS.map((part) => (
              <div key={part.name} className="ck-part">
                {/* eslint-disable-next-line @next/next/no-img-element */}
                <img src={photo(part.shot)} alt="" />
                <div>
                  <b>{part.name}</b>
                  <span>{part.sub}</span>
                </div>
              </div>
            ))}
          </div>
          <div className="ck-sum">
            <b>Price summary</b>
            <span>
              Flights <em>$4,860</em>
            </span>
            <span>
              Stays and experiences <em>$4,890</em>
            </span>
            <span>
              Taxes and fees <em>Included</em>
            </span>
            <span className="ck-total">
              Total for 2 <em>$9,750</em>
            </span>
            <span className="ck-book" data-hot="ck-book" data-on={booked || undefined}>
              {booked ? (
                <>
                  <Icon name="check" size={16} stroke={3} /> Booked for 2
                </>
              ) : (
                "Complete booking"
              )}
            </span>
            <small>Free cancellation on every item until Dec 20</small>
          </div>
        </div>
      </div>
    </div>
  );
}
