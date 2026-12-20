import type { Metadata } from "next";
import ExpandAll from "../../components/changelog/ExpandAll";
import ChangelogMarkdown from "../../components/changelog/Markdown";
import LegalHeader from "../../components/legal/LegalHeader";
import Footer from "../../components/sections/Footer";
import { KIND_LABEL, changeCount, countKinds, formatDate, releases } from "../../lib/changelog";

const title = "Changelog";
const description = "Every release of Sid, newest first: what is new, what got better and what was fixed.";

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
  ["improved", "Improved"],
  ["fix", "Fixes"],
] as const;

const plural = (count: number, one: string, many: string) => `${count} ${count === 1 ? one : many}`;

export default function Page() {
  const newest = releases[0];
  const first = releases[releases.length - 1];
  const counts = countKinds();
  const total = changeCount();
  const anyNote = releases.some((release) => release.changes.some((change) => change.body));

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
            {newest ? (
              <>
                <p className="section-lead">
                  Every release, newest first: what is new, what got better, what was fixed. Sid{" "}
                  <strong>{newest.version}</strong> is the newest, from{" "}
                  <time dateTime={newest.date}>{formatDate(newest.date)}</time>.
                </p>
                <ul className="cl-stats" aria-label="The changelog in numbers">
                  <li>
                    <strong>{releases.length}</strong> {releases.length === 1 ? "release" : "releases"}
                  </li>
                  <li>
                    <strong>{total}</strong> {total === 1 ? "change" : "changes"}
                  </li>
                  <li>
                    <strong>{counts.new}</strong> new
                  </li>
                  <li>
                    <strong>{counts.improved}</strong> improved
                  </li>
                  <li>
                    <strong>{counts.fix}</strong> {counts.fix === 1 ? "fix" : "fixes"}
                  </li>
                  <li>
                    since <time dateTime={first.date}>{formatDate(first.date)}</time>
                  </li>
                </ul>
              </>
            ) : (
              <p className="section-lead">
                The release notes begin with the next release of Sid. From then on every release is listed here: what is
                new, what got better and what was fixed.
              </p>
            )}
          </div>

          {newest ? (
            <>
              <div className="cl-controls" role="radiogroup" aria-label="Show">
                {FILTERS.map(([id, label]) => (
                  <span key={id} className="cl-filter">
                    <input type="radio" name="cl-kind" id={`cl-${id}`} defaultChecked={id === "all"} />
                    <label htmlFor={`cl-${id}`}>
                      {label}
                      <small>{id === "all" ? total : counts[id]}</small>
                    </label>
                  </span>
                ))}
                {anyNote ? <ExpandAll /> : null}
              </div>

              <div className="cl-layout">
                <nav className="legal-toc cl-toc" aria-label="Releases">
                  <p>Jump to</p>
                  <ol>
                    {releases.map((release) => (
                      <li
                        key={release.version}
                        data-kinds={[...new Set(release.changes.map((change) => change.kind))].join(" ")}
                      >
                        <a href={`#v${release.version}`}>Sid {release.version}</a>
                      </li>
                    ))}
                  </ol>
                </nav>

                <div className="cl-releases">
                  {releases.map((release) => (
                    <section
                      key={release.version}
                      id={`v${release.version}`}
                      className="cl-release"
                      aria-labelledby={`h${release.version}`}
                    >
                      <header>
                        <h2 id={`h${release.version}`}>Sid {release.version}</h2>
                        <p>
                          <time dateTime={release.date}>{formatDate(release.date)}</time>
                          <span>{plural(release.changes.length, "change", "changes")}</span>
                          {release === newest ? <span className="cl-latest">Latest</span> : null}
                        </p>
                      </header>
                      {release.summary ? <ChangelogMarkdown text={release.summary} className="cl-summary" /> : null}
                      <ul>
                        {release.changes.map((change, index) => (
                          <li key={`${release.version}-${index}`} className="cl-item" data-kind={change.kind}>
                            <span className={`cl-tag cl-tag-${change.kind}`}>{KIND_LABEL[change.kind]}</span>
                            <div className="cl-main">
                              {change.body ? (
                                <details>
                                  <summary>
                                    {change.area ? <b className="cl-area">{change.area}</b> : null}
                                    <span className="cl-title">{change.title}</span>
                                  </summary>
                                  <ChangelogMarkdown text={change.body} />
                                </details>
                              ) : (
                                <p className="cl-flat">
                                  {change.area ? <b className="cl-area">{change.area}</b> : null}
                                  <span className="cl-title">{change.title}</span>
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
            </>
          ) : null}
        </div>
      </main>
      <Footer />
    </>
  );
}
