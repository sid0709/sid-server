"use client";

import { useEffect, useRef, useState } from "react";
import { BROWSERS, CHECKED, GROUPS, MARKS, SOURCES, type Cell } from "../../lib/compare";
import { longDay } from "../../lib/format";
import { SidMark } from "../SidMark";
import Icon from "./Icon";

function FeatureCell({ cell }: { cell: Cell }) {
  if (typeof cell === "string") return <>{cell}</>;
  const [key, note] = cell;
  const [symbol, label] = MARKS[key];
  return <><span className={`mark ${key}`}><i aria-hidden="true">{symbol}</i>{label}</span>{note && <small>{note}</small>}</>;
}

export default function Comparison() {
  const [group, setGroup] = useState(0);
  const [rival, setRival] = useState("all");
  const manual = useRef(false);
  const scroll = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const narrow = matchMedia("(max-width:1100px)");
    const update = () => { if (!manual.current) setRival(narrow.matches ? "1" : "all"); };
    update();
    narrow.addEventListener("change", update);
    return () => narrow.removeEventListener("change", update);
  }, []);
  useEffect(() => { if (scroll.current) scroll.current.scrollLeft = 0; }, [rival, group]);

  const everything = rival === "all";
  const indices = everything ? BROWSERS.map((_,i) => i) : [0, Number(rival)];
  const rows = (GROUPS[group] ? [GROUPS[group]] : GROUPS).flatMap(g => g.rows);

  return <section className="landing-compare" id="compare">
    <div className="inner">
      <h2>Compare browsers</h2>
      <p className="lead">Eight desktop browsers, compared at their default settings.</p>
      <div className="filter">
        <div role="group" className="seg" id="features" aria-label="Feature group">
          {["Agent","Privacy","Browser","All features"].map((label,i) => <button key={label} aria-pressed={group === i} onClick={() => setGroup(i)}>{label}</button>)}
        </div>
        <label>Compare with <span className="selectwrap">
          <select id="rival" value={rival} aria-label="Browser to compare with Sid" onChange={e => {manual.current = true; setRival(e.target.value);}}>
            <option value="all">All browsers</option>
            {BROWSERS.slice(1).map((name,i) => <option key={name} value={i+1}>{name}</option>)}
          </select><Icon name="chev"/>
        </span></label>
      </div>
      <div className="scrollbox" tabIndex={0} role="region" aria-label="Feature comparison" ref={scroll}>
        <table id="matrix" className={everything ? "full" : ""}>
          <thead><tr><th scope="col">Feature</th>{indices.map(i => <th key={i} scope="col">{i === 0 && <SidMark width={23}/>} {BROWSERS[i]}</th>)}</tr></thead>
          <tbody>{rows.map(row => <tr key={row.feature}><th scope="row">{row.feature}</th>{indices.map(i => <td key={i}><FeatureCell cell={row.cells[i]}/></td>)}</tr>)}</tbody>
        </table>
      </div>
      <div className="tablefoot"><span>Desktop defaults · {longDay(CHECKED)}</span><span aria-live="polite">{`${rows.length} features · ${indices.length} browsers`}</span></div>
      <details className="notes"><summary>Sources and limitations</summary>
        <p>These entries reflect Sid’s comparison on {longDay(CHECKED)}. “No agent” means the feature does not apply. “Not found” means the vendor made no clear statement. † marks a feature absent from the reviewed pages without an explicit statement. Comet entries use search summaries of Perplexity’s pages. Availability can vary by plan and region.</p>
        <div id="refs">{SOURCES.map(([name, refs]) => <div key={name}><strong>{name}</strong> · {refs.map(([title, url],i) => <span key={url}>{i > 0 && ", "}<a href={url} target="_blank" rel="noopener noreferrer">{title}</a></span>)}</div>)}</div>
        <a href="/compare/">Full comparison table</a>
      </details>
    </div>
  </section>;
}
