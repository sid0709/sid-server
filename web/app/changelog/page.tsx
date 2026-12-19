import type { Metadata } from "next";
import ExpandAll from "../../components/changelog/ExpandAll";
import LegalHeader from "../../components/legal/LegalHeader";
import Footer from "../../components/sections/Footer";
import { changes } from "../../lib/changelog-data";
import { KIND_LABEL, countKinds, groupByDay, latestVersion } from "../../lib/changelog";

const title = "Changelog";
const description = "Everything that changed in Sid, release by release: what is new, what was fixed and what got faster.";

export const metadata: Metadata = {
  title: `${title} — Sid`,
  description,
  alternates: { canonical: "/changelog/" },
  openGraph: { title: `${title} — Sid`, description, url: "/changelog/", siteName: "Sid", type: "website" },
};

// The page is plain HTML. The filter is made of radio buttons and CSS (`:has`), so it works without scripts too.
const FILTERS = [
  ["all", "All"],
  ["new", "New"],
  ["fix", "Fixes"],
  ["faster", "Faster"],
] as const;

export default function Page() {
  const days = groupByDay();
  const counts = countKinds();
  const latest = latestVersion();
  const first = days[days.length - 1];
  const newest = days[0];

  return (
    <>
      <a className="skip-link" href="#main-content">
        Skip to content
      </a>
      <LegalHeader />
      <main id="main-content" className="changelog cl-page">
        <div className="container">
          <div className="legal-head">
            <p className="eyebrow">Changelog</p>
            <h1>What changed in Sid</h1>
            <p className="section-lead">
              Every release since the first, newest first: what is new, what was fixed, what got faster. Sid{" "}
              <strong>{latest}</strong> is the newest of them; the same list is in the app under Settings &gt; About.
            </p>
            <ul className="cl-stats" aria-label="The changelog in numbers">
              <li>
                <strong>{changes.length}</strong> changes
              </li>
              <li>
                <strong>{counts.new}</strong> new
              </li>
              <li>
                <strong>{counts.fix}</strong> fixes
              </li>
              <li>
                <strong>{counts.faster}</strong> faster
              </li>
              <li>
                since <time dateTime={first.date}>{first.label}</time>
              </li>
            </ul>
          </div>

          <div className="cl-controls" role="radiogroup" aria-label="Show">
            {FILTERS.map(([id, label]) => (
              <span key={id} className="cl-filter">
                <input type="radio" name="cl-kind" id={`cl-${id}`} defaultChecked={id === "all"} />
                <label htmlFor={`cl-${id}`}>
                  {label}
                  <small>{id === "all" ? changes.length : counts[id]}</small>
                </label>
              </span>
            ))}
            <ExpandAll />
          </div>

          <div className="cl-layout">
            <nav className="legal-toc cl-toc" aria-label="Days">
              <p>Jump to</p>
              <ol>
                {days.map((day) => (
                  <li key={day.date} data-kinds={[...new Set(day.changes.map((change) => change.kind))].join(" ")}>
                    <a href={`#d${day.date}`}>{day.label}</a>
                  </li>
                ))}
              </ol>
            </nav>

            <div className="cl-days">
              {days.map((day) => (
                <section key={day.date} id={`d${day.date}`} className="cl-day" aria-labelledby={`h${day.date}`}>
                  <header>
                    <h2 id={`h${day.date}`}>
                      <time dateTime={day.date}>{day.label}</time>
                    </h2>
                    <p>
                      {day.range ? <span className="cl-range">{day.range}</span> : null}
                      <span>{day.changes.length} changes</span>
                      {day === newest ? <span className="cl-latest">Latest</span> : null}
                    </p>
                  </header>
                  <ul>
                    {day.changes.map((change, index) => (
                      <li key={`${day.date}-${index}`} className="cl-item" data-kind={change.kind}>
                        <span className={`cl-tag cl-tag-${change.kind}`}>{KIND_LABEL[change.kind]}</span>
                        <div className="cl-main">
                          {change.note ? (
                            <details>
                              <summary>
                                {change.area ? <b className="cl-area">{change.area}</b> : null}
                                <span className="cl-title">{change.title}</span>
                                {change.version ? <code className="cl-ver">{change.version}</code> : null}
                              </summary>
                              <p>{change.note}</p>
                            </details>
                          ) : (
                            <p className="cl-flat">
                              {change.area ? <b className="cl-area">{change.area}</b> : null}
                              <span className="cl-title">{change.title}</span>
                              {change.version ? <code className="cl-ver">{change.version}</code> : null}
                            </p>
                          )}
                        </div>
                      </li>
                    ))}
                  </ul>
                </section>
              ))}
            </div>
          </div>
        </div>
      </main>
      <Footer />
    </>
  );
}
