// Daybook, a made-up calendar drawn the way a week view looks: the person's week, the two colleagues' calendars the
// agent ticks on, the free half hour on Thursday, the new event's editor and the event once it is saved.

import { FAV } from "../missions";
import { FavBadge, Icon } from "../icons";
import { flag, type ShowView } from "../view";

const DAYS = [
  ["MON", "30"],
  ["TUE", "1"],
  ["WED", "2"],
  ["THU", "3"],
  ["FRI", "4"],
];
const FIRST_HOUR = 9;
const HOURS = 10;
const ROW = 68;

type Event = { day: number; at: number; long: number; title: string; tone: string; who: "me" | "sarah" | "david" };

const EVENTS: Event[] = [
  { day: 0, at: 9, long: 0.5, title: "Team standup", tone: "blue", who: "me" },
  { day: 0, at: 14, long: 1, title: "HarborRun check-in", tone: "blue", who: "me" },
  { day: 1, at: 11, long: 1, title: "Media review", tone: "violet", who: "me" },
  { day: 2, at: 12.5, long: 1, title: "Lunch with Sophia", tone: "green", who: "me" },
  { day: 3, at: 9, long: 0.5, title: "Team standup", tone: "blue", who: "me" },
  { day: 3, at: 15, long: 1, title: "Design sync", tone: "orange", who: "me" },
  { day: 4, at: 16, long: 1, title: "Creative review", tone: "orange", who: "me" },
  { day: 0, at: 10, long: 1, title: "Client call", tone: "teal", who: "sarah" },
  { day: 2, at: 15, long: 1, title: "Analytics", tone: "teal", who: "sarah" },
  { day: 3, at: 11, long: 1, title: "Client prep", tone: "teal", who: "sarah" },
  { day: 3, at: 13.5, long: 1, title: "Budget review", tone: "teal", who: "sarah" },
  { day: 1, at: 9.5, long: 1, title: "Vendor call", tone: "amber", who: "david" },
  { day: 3, at: 14.5, long: 0.5, title: "1:1 with Mia", tone: "amber", who: "david" },
  { day: 4, at: 11, long: 1, title: "Planning", tone: "amber", who: "david" },
];

const top = (at: number) => (at - FIRST_HOUR) * ROW;
const hourName = (h: number) => (h === 12 ? "12 PM" : h > 12 ? `${h - 12} PM` : `${h} AM`);

function Check({ on, tone, hot, name }: { on: boolean; tone: string; hot?: string; name: string }) {
  return (
    <div className="cal-cal" data-hot={hot}>
      <span className="cal-box" data-tone={tone} data-on={on || undefined}>
        {on && <Icon name="check" size={11} stroke={3.4} />}
      </span>
      {name}
    </div>
  );
}

export function Calendar({ view }: { view: ShowView }) {
  const f = (name: string) => flag(view, "cal", name);
  const shown = EVENTS.filter((e) => e.who === "me" || (e.who === "sarah" && f("sarah")) || (e.who === "david" && f("david")));
  return (
    <div className="cal">
      <div className="cal-head">
        <FavBadge fav={FAV.cal} size={26} />
        <b className="cal-brand">Daybook</b>
        <span className="cal-today">Today</span>
        <Icon name="back" size={16} />
        <Icon name="forward" size={16} />
        <span className="cal-month">November – December 2026</span>
        <span className="cal-view">Week</span>
      </div>
      <div className="cal-main">
        <div className="cal-side">
          <span className="cal-create">
            <Icon name="plus" size={16} /> Create
          </span>
          <div className="cal-group">My calendars</div>
          <Check on tone="blue" name="Emily Rivera" />
          <Check on tone="green" name="Tasks" />
          <div className="cal-group">Other calendars</div>
          <Check on={!!f("sarah")} tone="teal" hot="cal-cb-sarah" name="Sarah Mitchell" />
          <Check on={!!f("david")} tone="amber" hot="cal-cb-david" name="David Collins" />
          <Check on tone="green" name="Holidays in United States" />
        </div>
        <div className="cal-week">
          <div className="cal-days">
            <span />
            {DAYS.map(([dow, num], i) => (
              <span key={dow} data-today={i === 1 || undefined}>
                <small>{dow}</small>
                <b>{num}</b>
              </span>
            ))}
          </div>
          <div className="cal-grid" style={{ height: HOURS * ROW }}>
            {Array.from({ length: HOURS }, (_, i) => (
              <div key={i} className="cal-hour" style={{ top: i * ROW }}>
                <small>{hourName(FIRST_HOUR + i)}</small>
              </div>
            ))}
            <div className="cal-cols">
              {DAYS.map(([dow], day) => (
                <div key={dow} className="cal-col">
                  {shown
                    .filter((e) => e.day === day)
                    .map((e) => (
                      <div
                        key={e.title + e.at}
                        className="cal-ev"
                        data-tone={e.tone}
                        data-other={e.who !== "me" || undefined}
                        style={{ top: top(e.at) + 1, height: e.long * ROW - 3 }}
                      >
                        {e.title}
                      </div>
                    ))}
                  {day === 3 && (
                    <>
                      <div
                        className="cal-slot"
                        data-hot="cal-slot"
                        data-on={(f("slot") && !f("saved")) || undefined}
                        style={{ top: top(10) + 1, height: ROW / 2 - 3 }}
                      >
                        {f("slot") && !f("saved") && "10:00 – 10:30"}
                      </div>
                      {f("saved") && (
                        <div className="cal-ev cal-new" data-hot="cal-ev" data-tone="violet" style={{ top: top(10) + 1, height: ROW / 2 - 3 }}>
                          2027 Q1 Marketing Strategy
                        </div>
                      )}
                    </>
                  )}
                </div>
              ))}
            </div>
            {f("dlg") && <Editor view={view} />}
            {f("pop") && (
              <div className="cal-pop">
                <span className="cal-popbar" />
                <b>2027 Q1 Marketing Strategy</b>
                <span>Thursday, December 3 · 10:00 – 10:30 AM</span>
                <span className="cal-poprow">
                  <Icon name="user" size={14} /> Sarah Mitchell, David Collins · invited
                </span>
                <span className="cal-poprow">
                  <Icon name="pin" size={14} /> Glass room, 32F
                </span>
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

function Editor({ view }: { view: ShowView }) {
  const f = (name: string) => flag(view, "cal", name);
  return (
    <div className="cal-dlg">
      <div className="cal-title" data-hot="cal-title">
        {f("title") ? <span>{f("title")}</span> : <span className="cal-ph">Add title</span>}
        {f("focus") === "title" && <i className="sw-caret" />}
      </div>
      <div className="cal-kinds">
        <span data-on>Event</span>
        <span>Task</span>
        <span>Booking page</span>
      </div>
      <div className="cal-line">
        <Icon name="calendar" size={15} />
        <div>
          Thursday, December 3 · 10:00 – 10:30 AM
          <small>Does not repeat</small>
        </div>
      </div>
      <div className="cal-line" data-hot="cal-guests">
        <Icon name="user" size={15} />
        <div className="cal-guests">
          {Number(f("guests") ?? 0) >= 1 && (
            <span className="cal-guest">
              <i style={{ background: "#2F8F83" }}>SM</i>Sarah Mitchell
            </span>
          )}
          {Number(f("guests") ?? 0) >= 2 && (
            <span className="cal-guest">
              <i style={{ background: "#A86B12" }}>DC</i>David Collins
            </span>
          )}
          {f("who") ? (
            <span>
              <span>{f("who")}</span>
              <i className="sw-caret" />
            </span>
          ) : (
            Number(f("guests") ?? 0) < 2 && <span className="cal-ph">Add guests</span>
          )}
          {Number(f("guests") ?? 0) >= 2 && <small className="cal-free">Everyone is available</small>}
        </div>
      </div>
      <div className="cal-line">
        <Icon name="pin" size={15} />
        Glass room, 32F
      </div>
      <div className="cal-line" data-hot="cal-desc">
        <Icon name="more" size={15} stroke={3} />
        {f("desc") ? (
          <span>
            <span>{f("desc")}</span>
            {f("focus") === "desc" && <i className="sw-caret" />}
          </span>
        ) : (
          <span className="cal-ph">Add description</span>
        )}
      </div>
      <div className="cal-dlgfoot">
        <span>More options</span>
        <span className="cal-save" data-hot="cal-save">
          Save
        </span>
      </div>
    </div>
  );
}
