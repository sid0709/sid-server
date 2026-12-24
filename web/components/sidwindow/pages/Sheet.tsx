// Gridline, a made-up spreadsheet: the comparison table the agent fills a row at a time, then selects, bolds and fills
// the header of. Each cell carries `data-hot="cell-A1"` so Sid's cursor can go to it.

import { FAV } from "../missions";
import { FavBadge, Icon } from "../icons";
import { flag, type ShowView } from "../view";

const COLS = ["A", "B", "C", "D", "E", "F", "G"];
const WIDTHS = [96, 118, 108, 118, 148, 82, 60];
const ROWS: string[][] = [
  ["Brand", "Campaign", "Channel", "Audience", "Offer", "Reach"],
  ["Velora", "Run the Night", "Social video", "New buyers", "Free returns", "4.2M"],
  ["Pacewell", "Off the Map", "Creators", "Trail runners", "20% sign-up code", "2.8M"],
  ["Brisa", "Your First Mile", "Search ads", "First-time runners", "15% off first order", "1.9M"],
];
const LINES = 18;

/** Whether cell (col, row), both from 0, is inside the selection `sel`. */
function inside(sel: string, col: number, row: number) {
  if (sel === "all") return col <= 5 && row <= 3;
  if (sel === "head") return col <= 5 && row === 0;
  return sel === `${COLS[col]}${row + 1}`;
}

export function Sheet({ view }: { view: ShowView }) {
  const f = (name: string) => flag(view, "sheet", name);
  const sel = String(f("sel") ?? "");
  const range = sel === "all" || sel === "head";
  const cellText = (col: number, row: number) => (row < ROWS.length && f(`r${row}`) ? (ROWS[row][col] ?? "") : "");
  const current = sel && !range ? cellText(COLS.indexOf(sel[0]), Number(sel.slice(1)) - 1) : range ? "Brand" : "";
  return (
    <div className="sheet">
      <div className="sheet-head">
        <FavBadge fav={FAV.sheet} size={30} />
        <div>
          <b>Holiday campaigns compared</b>
          <span className="sheet-menus">
            {["File", "Edit", "View", "Insert", "Format", "Data", "Tools"].map((m) => (
              <span key={m}>{m}</span>
            ))}
          </span>
        </div>
        <span className="sheet-share">
          <Icon name="lock" size={14} /> Share
        </span>
        <span className="ss-me">ER</span>
      </div>
      <div className="sheet-tools">
        <Icon name="back" size={15} />
        <Icon name="forward" size={15} />
        <span className="sheet-sep" />
        <span>100%</span>
        <span>$</span>
        <span>%</span>
        <span className="sheet-sep" />
        <span>Inter</span>
        <span>11</span>
        <span className="sheet-tool" data-hot="sh-bold" data-on={f("bold") || undefined}>
          <b>B</b>
        </span>
        <span className="sheet-tool">
          <i>I</i>
        </span>
        <span className="sheet-tool" data-hot="sh-fill" data-on={f("fill") || undefined}>
          <span className="sheet-bucket" />
        </span>
      </div>
      <div className="sheet-formula">
        <span className="sheet-ref">{range ? (sel === "all" ? "A1:F4" : "A1:F1") : sel || "A1"}</span>
        <i>fx</i>
        <span>{current}</span>
      </div>
      <div className="sheet-grid">
        <div className="sheet-row sheet-cols">
          <span className="sheet-num" />
          {COLS.map((c, i) => (
            <span key={c} style={{ width: WIDTHS[i] }}>
              {c}
            </span>
          ))}
        </div>
        {Array.from({ length: LINES }, (_, row) => (
          <div key={row} className="sheet-row" data-head={(row === 0 && f("r0")) || undefined}>
            <span className="sheet-num">{row + 1}</span>
            {COLS.map((c, col) => {
              const text = cellText(col, row);
              return (
                <span
                  key={c}
                  data-hot={row < 4 ? `cell-${c}${row + 1}` : undefined}
                  className="sheet-cell"
                  data-sel={(sel && inside(sel, col, row)) || undefined}
                  data-range={range || undefined}
                  data-bold={(row === 0 && f("bold")) || undefined}
                  data-fill={(row === 0 && f("fill")) || undefined}
                  data-num={col === 5 && row > 0 ? true : undefined}
                  style={{ width: WIDTHS[col] }}
                >
                  {text && <span className="ss-fade">{text}</span>}
                </span>
              );
            })}
          </div>
        ))}
      </div>
      <div className="sheet-foot">
        <Icon name="plus" size={15} />
        <span data-on>Sheet1</span>
      </div>
    </div>
  );
}
