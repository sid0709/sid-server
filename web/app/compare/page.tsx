// Sid next to seven other browsers (lib/compare.ts holds the cells and their sources).

import type { Metadata } from "next";
import JsonLd from "../../components/site/JsonLd";
import { BROWSERS, CHECKED, GROUPS, MARKS, SOURCES, type Cell } from "../../lib/compare";
import { day } from "../../lib/format";
import { breadcrumbs, pageMeta } from "../../lib/seo";

export const metadata: Metadata = pageMeta({
  title: "Sid vs Chrome, Safari, Edge, Firefox, Brave, Dia and Comet",
  description: "Feature by feature: which browsers have an AI agent, which models it can use, what they block by default, how they encrypt sync, and where they run.",
  path: "/compare/",
});

function Value({ cell, own }: { cell: Cell; own: boolean }) {
  const cls = own ? "own" : undefined;
  if (typeof cell === "string") return <td className={cls}>{cell}</td>;
  const [mark, note] = cell;
  const [sign, word] = MARKS[mark];
  return (
    <td className={cls}>
      <b className={mark === "yes" || mark === "partly" ? undefined : "off"}>
        {sign} {word}
      </b>
      {note && <span>{note}</span>}
    </td>
  );
}

export default function Page() {
  return (
    <main id="main-content">
      <header className="hero">
        <h1>Sid next to the browsers you know</h1>
        <p className="lead">Chrome, Safari, Edge, Firefox, Brave, Dia and Comet, on their desktop versions with default settings.</p>
      </header>

      <section className="prose">
        <h2>Where Sid is different</h2>
        <p>
          <strong>You pick the model.</strong> Sid runs its agent on your own OpenRouter or OpenAI key, or on a Claude or ChatGPT plan. It is not tied to one company’s model or to a subscription from the browser maker.
        </p>
        <p>
          <strong>You set how far it goes.</strong> Four modes, from read only to fully automatic, and secrets it can use without ever reading them.
        </p>
        <p>
          <strong>Private from the start.</strong> Ads, trackers and third-party cookies are blocked, sync is encrypted on your device with end-to-end encryption one switch away, and there is a Tor window when you need one.
        </p>
        <p>
          <strong>Where others are ahead.</strong> Sid has no Linux package and no iPhone app on the App Store yet. Wait if you need either.
        </p>
      </section>

      {GROUPS.map((group, g) => (
        <section key={group.title} className="compare" style={g === 0 ? { paddingTop: 56 } : undefined}>
          <h2>{group.title}</h2>
          <div className="table-wrap">
            <table className="table">
              <thead>
                <tr>
                  <th scope="col">Feature</th>
                  {BROWSERS.map((name, i) => (
                    <th key={name} scope="col" className={i === 0 ? "own" : undefined}>
                      {name}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {group.rows.map((row) => (
                  <tr key={row.feature}>
                    <th scope="row">{row.feature}</th>
                    {row.cells.map((cell, i) => (
                      <Value key={BROWSERS[i]} cell={cell} own={i === 0} />
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      ))}

      <div className="footnotes" style={{ maxWidth: 1288 }}>
        <p>As of {day(CHECKED)}. “–” means the browser has no agent for the row to apply to. “Not found” means no statement either way. † No maker statement: the feature is not offered in the pages we read. Perplexity Comet entries rest on search summaries of Perplexity’s pages, which could not be opened directly. These products change quickly.</p>
        <p>
          <strong>Sources</strong>
        </p>
        <ul>
          {SOURCES.map(([name, links]) => (
            <li key={name}>
              {name}:{" "}
              {links.map(([text, url], i) => (
                <span key={url}>
                  {i > 0 && ", "}
                  <a href={url}>{text}</a>
                </span>
              ))}
            </li>
          ))}
        </ul>
      </div>
      <JsonLd data={breadcrumbs([["Compare", "/compare/"]])} />
    </main>
  );
}
