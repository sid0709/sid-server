// Skyhop, a made-up travel site: its header, which every trip page shares, and the flight search the agent sets up
// for two travelers, narrows to refundable fares and picks from.

import { FAV, photo } from "../missions";
import { FavBadge, Icon } from "../icons";
import { flag, type ShowView } from "../view";

export function SkyhopHead() {
  return (
    <div className="sky-head">
      <FavBadge fav={FAV.skyhop} size={30} />
      <b className="sky-brand">skyhop</b>
      <span>Stays</span>
      <span data-on>Flights</span>
      <span>Things to do</span>
      <span>Trips</span>
      <span className="sky-me">ER</span>
    </div>
  );
}

const FLIGHTS = [
  { line: "Polaris Air", tone: "#2F4FB3", dep: "12:25 PM", arr: "4:40 PM", plus: "+1", long: "14h 15m", stops: "Nonstop", each: "$1,070", two: "$2,140" },
  { line: "Meridian", tone: "#8A3FA0", dep: "1:50 PM", arr: "6:15 PM", plus: "+1", long: "14h 25m", stops: "Nonstop", each: "$1,010", two: "$2,020" },
  { line: "Northwind", tone: "#2E7D6B", dep: "10:05 AM", arr: "4:30 PM", plus: "+1", long: "16h 25m", stops: "1 stop · YVR", each: "$905", two: "$1,810" },
];

export function Flights({ view }: { view: ShowView }) {
  const f = (name: string) => flag(view, "flights", name);
  return (
    <div className="sky">
      <SkyhopHead />
      <div className="fl-search">
        <div className="fl-field">
          <small>From</small>
          New York (JFK)
        </div>
        <span className="fl-swap">⇄</span>
        <div className="fl-field">
          <small>To</small>
          Tokyo (HND)
        </div>
        <div className="fl-field fl-dates">
          <small>Dates</small>
          Thu, Dec 24 – Sat, Jan 2
        </div>
        <div className="fl-field fl-who" data-hot="fl-two" data-on={f("two") || undefined}>
          <small>Travelers</small>
          <span>{f("two") ? "2 adults" : "1 adult"}</span>
        </div>
      </div>
      <div className="fl-filters">
        <span className="fl-check" data-hot="fl-ref" data-on={f("ref") || undefined}>
          <i>{f("ref") && <Icon name="check" size={11} stroke={3.4} />}</i>
          Refundable only
        </span>
        <span className="fl-check">
          <i />
          Nonstop
        </span>
        <span className="fl-check">
          <i />
          Window seats
        </span>
        <span className="fl-sort">Sort: Recommended</span>
      </div>
      {f("res") ? (
        <div className="fl-results">
          <div className="fl-banner">
            {/* eslint-disable-next-line @next/next/no-img-element */}
            <img src={photo("flight-wing")} alt="" />
            <div>
              <b>Refundable fares to Tokyo</b>
              <span>Change or cancel for a full refund until the day you fly.</span>
            </div>
          </div>
          {FLIGHTS.map((fl, i) => (
            <div key={fl.line} className="fl-card" data-on={(i === 0 && f("pick")) || undefined}>
              <span className="fl-line" style={{ background: fl.tone }}>
                {fl.line[0]}
              </span>
              <div className="fl-times">
                <b>
                  {fl.dep} → {fl.arr}
                  <sup>{fl.plus}</sup>
                </b>
                <span>
                  {fl.line} · JFK – HND
                </span>
              </div>
              <div className="fl-long">
                <b>{fl.long}</b>
                <span>{fl.stops}</span>
              </div>
              <div className="fl-price">
                <b>{fl.two}</b>
                <span>{fl.each} per person</span>
                <em>Refundable</em>
              </div>
              <span className="fl-select" data-hot={i === 0 ? "fl-sel-0" : undefined}>
                {i === 0 && f("pick") ? "Selected" : "Select"}
              </span>
            </div>
          ))}
        </div>
      ) : (
        <div className="fl-wait">Choose travelers and filters to see fares.</div>
      )}
      {f("sum") && (
        <div className="fl-sum">
          <Icon name="plane" size={18} />
          <div>
            <b>3 flights for 2 · $4,860</b>
            <span>JFK → HND · KIX → CDG · CDG → JFK, all refundable</span>
          </div>
          <em>Saved to your trip</em>
        </div>
      )}
    </div>
  );
}
