"use client";

import { useRef, useState } from "react";
import { benchmarks, duration, percent, voyagerRun, type Board } from "../../lib/benchmarks";
import { longDay } from "../../lib/format";

const money = (value: number) => "$" + value.toFixed(4).replace(/0+$/, "").replace(/\.$/, "");
const count = (b: Board, first: boolean) => first ? b.sid?.ran : b.sid?.reviewedOf;
const result = (b: Board, first: boolean) => {
  const score = first ? b.sid?.firstTry : b.sid?.reviewed;
  return score == null ? "Not run" : percent(b, score);
};
const timeLabels = ["Under 1 min", "1 to 2 min", "2 to 5 min", "Over 5 min"];

function Counts({ items }: { items: [string, string | number][] }) {
  return <div className="sitecount">{items.map(([label,count]) => <div key={label}><span>{label}</span><b>{count}</b></div>)}</div>;
}

function Inspector({ board: b, first }: { board: Board; first: boolean }) {
  const s = b.sid;
  const passed = first ? s?.firstPassed : s?.reviewedPassed;
  return <>
    <div>
      <h3>{b.name}</h3>
      {s && <div className="stat"><span>{result(b, first)}</span><small>{passed == null ? `Mean over ${count(b,first)} tasks` : `${passed} of ${count(b,first)} passed`}</small></div>}
      <p>{b.about}</p>
      {s ? <>
        <p>{s.ran} attempted · {s.leftOut} excluded · {s.reruns} retries · {s.overturned} verdicts reversed.</p>
        <p className="meta">Median of {s.medianSteps} steps and {Math.round(s.medianSeconds)} seconds. Model cost per task ranged up to {money(s.maxCost)}, with a median of {money(s.medianCost)}.</p>
        <p className="meta">Model · {s.model}<br/>Judge · {s.judge}</p>
      </> : <p>No Sid score is available.</p>}
      <div className="lineLink"><a href={b.source} target="_blank" rel="noopener noreferrer">View the published leaderboard</a></div>
    </div>
    <div>
      <h4>Published full-set scores</h4>
      <div className="ranking">{b.published.map(p => <div className="rank" key={p.who}><span>{p.who}</span><strong>{percent(b,p.score)}</strong><small>{p.detail}{p.self ? " · Self-reported" : ""}</small><i aria-hidden="true"><b style={{width: `${p.score}%`}}/></i></div>)}</div>
      <p className="meta">Leaderboard snapshot · {b.updated}</p>
    </div>
    {s && <details className="notes"><summary>Time distribution{s.sites.length ? " and results by site" : ""}</summary>
      <p>All {s.ran} tasks attempted</p>
      <Counts items={timeLabels.map((label,i) => [label, s.times[i]])}/>
      {!!s.sites.length && <><p>Reviewed passes by website</p><Counts items={s.sites.map(([label,n]) => [String(label),n])}/></>}
    </details>}
  </>;
}

export default function Benchmarks() {
  const [first, setFirst] = useState(false);
  const [selected, setSelected] = useState(0);
  const inspector = useRef<HTMLDivElement>(null);
  const select = (i: number) => {
    setSelected(i);
    const area = inspector.current;
    if (area && area.getBoundingClientRect().top > innerHeight * .66) area.scrollIntoView({block:"center"});
  };
  return <section id="benchmarks" className="inner bench">
    <h2>Benchmarks</h2>
    <p className="lead">Sid’s runs cover part of each test. The published full-set scores give context, but the task sets differ. Choose a benchmark to inspect the results.</p>
    <div className="filter">
      <div className="seg" id="scoring" role="group" aria-label="Scoring method">
        <button aria-pressed={!first} onClick={() => setFirst(false)}>Reviewed</button>
        <button aria-pressed={first} onClick={() => setFirst(true)}>First attempt</button>
      </div><span className="muted">Sid {voyagerRun.version} · {longDay(voyagerRun.date)}</span>
    </div>
    <div className="scrollbox" role="region" aria-label="Benchmark summary" tabIndex={0}>
      <table id="board">
        <thead><tr>{["Benchmark","Sid",first ? "Attempted" : "Judged","Median time","Avg. cost","Best published, full set"].map(label => <th scope="col" key={label}>{label}</th>)}</tr></thead>
        <tbody>{benchmarks.boards.map((b,i) => { const s = b.sid, pub = b.published[0]; return <tr key={b.id} className={selected === i ? "active" : ""} onClick={() => select(i)}>
          <th scope="row"><button aria-controls="inspector" aria-pressed={selected===i}>{b.name}</button></th>
          <td>{result(b,first)}</td><td>{s ? `${count(b,first)} of ${b.tasks.toLocaleString("en-US")}` : "–"}</td>
          <td>{s ? duration(s.medianSeconds) : "–"}</td><td>{s ? money(s.costPerTask) : "–"}</td>
          <td>{pub ? <>{percent(b,pub.score)} <small>{pub.who}</small></> : "–"}</td>
        </tr>; })}</tbody>
      </table>
    </div>
    <p className="explain"><span>{first ? "First attempts include all tasks run, before retries or review." : "Reviewed results use each task’s best recorded outcome, with retries and human review. Tasks without a verdict are excluded."}</span> Odysseys 2 is a mean score out of 100. Time and cost cover the whole run.</p>
    <div className="analysis" id="inspector" aria-live="polite" ref={inspector}><Inspector key={selected} board={benchmarks.boards[selected]} first={first}/></div>
    <details className="notes"><summary>How Sid measures each task</summary>
      <p>Each task starts in a fresh profile in the Sid app. The runner declines requests for approval. Reviewed scores use the best recorded outcome per task after retries and manual review. Cases that could not be judged or ended waiting for a person are excluded. First attempts include all runs before review.</p>
      <p>This development build is newer than the Mac release. Costs cover model usage only. Odysseys 2 reports the mean share of rubric items completed on a 100-point scale. The other Sid scores show the percentage of successful tasks. Some leaderboard entries are self-reported.</p>
      <a href="/benchmarks/">Benchmark report on helpmesid.com</a>
    </details>
  </section>;
}
