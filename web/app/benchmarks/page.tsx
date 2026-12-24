// Sid on the public web-agent benchmarks: the scores with their task counts, WebVoyager in detail, and how each number
// was reached. Every figure about Sid comes from content/benchmarks.json.

import type { Metadata } from "next";
import JsonLd from "../../components/site/JsonLd";
import { benchmarks, board, dollars, duration, percent, voyager, voyagerRun } from "../../lib/benchmarks";
import { day } from "../../lib/format";
import { breadcrumbs, pageMeta } from "../../lib/seo";

const run = voyagerRun;
const passed = percent(voyager, run.reviewed);

export const metadata: Metadata = pageMeta({
  title: "Sid browser agent benchmarks: WebVoyager, Odysseys, BrowseComp",
  description: `Sid scores ${passed} on ${run.reviewedOf} judged WebVoyager tasks of ${voyager.tasks}, at ${dollars(run.costPerTask)} a task. Odysseys, Odysseys 2 and BrowseComp results, with how each was measured.`,
  path: "/benchmarks/",
});

const TIMES = ["Under 1 minute", "1 to 2 minutes", "2 to 5 minutes", "Over 5 minutes"];

export default function Page() {
  const odysseys = board("odysseys").sid!;
  const second = board("odysseys2").sid!;
  const browse = board("browsecomp").sid!;
  const scores = [{ who: `Sid (${run.reviewedOf} judged tasks)`, score: run.reviewed!, own: true }, ...voyager.published.map((p) => ({ ...p, own: false }))];

  return (
    <main id="main-content">
      <header className="prose w8">
        <h1>How Sid does on public tests</h1>
        <p>We measure the Sid app itself, not a separate harness, on the tests that browser agents publish. Each task starts Sid with a new, empty profile; Sid types the task into its own agent panel and works with nobody at the keyboard. A question that needs a yes is answered no.</p>
        <p>Each score is the best result Sid has recorded on that test: a failed task may be run again, and a task that could not be judged, or that ended waiting for a person, is left out. The runs cover part of each test so far, and the count of judged tasks is shown beside every score.</p>
      </header>

      <div className="band">
        <div className="table-wrap">
          <table className="table min-760">
            <thead>
              <tr>
                <th scope="col">Benchmark</th>
                <th scope="col">Tasks judged</th>
                <th scope="col">Sid</th>
                <th scope="col">Median time</th>
                <th scope="col">Cost a task</th>
                <th scope="col">Best published, full set</th>
              </tr>
            </thead>
            <tbody>
              {benchmarks.boards.map((b) => (
                <tr key={b.id}>
                  <th scope="row">{b.name}</th>
                  <td>{b.sid ? `${b.sid.reviewedOf} of ${b.tasks}` : "Not run"}</td>
                  <td>{b.sid ? <strong>{percent(b, b.sid.reviewed!)}</strong> : "–"}</td>
                  <td>{b.sid ? duration(b.sid.medianSeconds!) : "–"}</td>
                  <td>{b.sid ? dollars(b.sid.costPerTask!) : "–"}</td>
                  <td>
                    {percent(b, b.published[0]!.score)} {b.published[0]!.who}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>

      <section className="prose w8">
        <h2>WebVoyager</h2>
        <p>{voyager.tasks} errands on 15 popular websites, from Allrecipes to Wolfram Alpha, judged pass or fail. It is the closest public test to everyday browsing.</p>
        <div className="bars">
          {scores.map((row) => (
            <div key={row.who} className={row.own ? "bar own" : "bar"}>
              <span>{row.who}</span>
              <i aria-hidden="true">
                <b style={{ width: `${row.score}%` }} />
              </i>
              <span>{row.score}%</span>
            </div>
          ))}
        </div>
        <p className="caption">
          Published: <a href={voyager.source}>leaderboard.steel.dev</a>, updated {day(voyager.updated)}, over the full test. Sid: {run.reviewedOf} judged tasks.
        </p>

        <h3>Every judged task, by website</h3>
        <p>Each square is one task Sid completed.</p>
        <ul className="sites">
          {(run.sites as [string, number][]).map(([name, count]) => (
            <li key={name}>
              <span>{name}</span>
              <span className="squares" aria-hidden="true">
                {Array.from({ length: count }, (_, i) => (
                  <i key={i} />
                ))}
              </span>
              <span>
                {count}/{count}
              </span>
            </li>
          ))}
        </ul>

        <h3>How the number was reached</h3>
        <p>
          {run.ran} tasks were run. {run.leftOut} could not be judged and are left out: a site blocked the browser, a date had passed, a product was no longer sold, or a question had no fixed answer. {run.reruns} tasks passed on a second run with a newer build. {run.overturned} verdicts were corrected on review, mostly where the judge, which sees only screenshots, missed evidence on a page Sid had read.
        </p>

        <h3>Time and cost</h3>
        <p>
          A typical task took {run.medianSteps} steps and {Math.round(run.medianSeconds!)} seconds, and cost {dollars(run.medianCost)} of model use; the average was {dollars(run.costPerTask)} and the most expensive {dollars(run.maxCost)}.
        </p>
        <div className="table-wrap">
          <table className="table">
            <thead>
              <tr>
                <th scope="col">Time to finish</th>
                <th scope="col">Tasks</th>
              </tr>
            </thead>
            <tbody>
              {TIMES.map((name, i) => (
                <tr key={name}>
                  <th scope="row">{name}</th>
                  <td>{run.times[i]}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>

      <section className="prose w8">
        <h2>Odysseys and Odysseys 2</h2>
        <p>Long errands that cross many sites, run on the live web and graded against a checklist for each task. Odysseys has 200 tasks from real browsing sessions; a task counts only if every item passes. Odysseys 2 has 100 tasks built from real requests to Browser Use, and reports the average share of items passed.</p>
        <p>
          Sid completed {odysseys.reviewedPassed} of {odysseys.reviewedOf} judged Odysseys tasks perfectly ({odysseys.leftOut} more could not be judged or ended waiting for a person, and are left out), and averaged {second.reviewed} over {second.reviewedOf} Odysseys 2 tasks. These tasks take far longer, a median of {duration(odysseys.medianSeconds!)} and {duration(second.medianSeconds!)}, which is where Sid needs the most work: each step waits on the model, and slow sites add up.
        </p>
      </section>

      <section className="prose w8">
        <h2>BrowseComp</h2>
        <p>
          1,266 questions whose answers are hard to find and easy to check. It measures search and persistence more than control of a browser, and most published entries are models with their own search tools. Sid answered {browse.reviewedPassed} of {browse.reviewedOf}.
        </p>
      </section>

      <section className="prose w8">
        <h2>What comes next</h2>
        <p>Full runs of a single build, GAIA, and browser speed tests (Speedometer, MotionMark, JetStream), which have not been measured for this release. This page will change as those results arrive.</p>
      </section>

      <div className="footnotes w8">
        <p>
          Runs of {day(run.date)}, on Sid {run.version}, a development build newer than the Mac release. Driving model {run.model}. Judge {run.judge} (Odysseys 2: {second.judge}), with verdicts reviewed by hand. Costs are model costs only. Scores on part of a test are not directly comparable with full-set scores. Some published scores are reported by their own makers.
        </p>
      </div>
      <JsonLd data={breadcrumbs([["Benchmarks", "/benchmarks/"]])} />
    </main>
  );
}
