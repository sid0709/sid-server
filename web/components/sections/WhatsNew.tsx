import { KIND_LABEL, changeCount, excerpt, formatDate, releases } from "../../lib/changelog";

// What the newest release brought, from the same changelog as the changelog page (lib/changelog.ts): its first few
// changes in the order they were written, the most important first. Nothing is fetched.
const SHOWN = 6;

export default function WhatsNew() {
  const newest = releases[0];
  const total = changeCount();
  return (
    <section id="whats-new" className="whats-new">
      <div className="container">
        <div className="section-head" data-reveal>
          <span className="eyebrow">WHAT&apos;S NEW</span>
          <h2>
            Sid changes <span className="grad">every day.</span>
          </h2>
          <p className="section-lead">
            {newest
              ? `Sid ${newest.version} is the newest release, from ${formatDate(newest.date)}. ${
                  newest.summary ? `${excerpt(newest.summary, 200)} ` : ""
                }Here is what it brought; the changelog has every release.`
              : "The release notes begin with the next release of Sid: what is new, what got better and what was fixed will be here."}
          </p>
        </div>
        {newest ? (
          <div className="wn-grid" data-reveal>
            {newest.changes.slice(0, SHOWN).map((change, index) => (
              <article className="wn-card" key={`${newest.version}-${index}`}>
                <span className={`cl-tag cl-tag-${change.kind}`}>{KIND_LABEL[change.kind]}</span>
                <h3>{change.title}</h3>
                {change.body ? <p>{excerpt(change.body)}</p> : null}
                <footer>
                  {change.area ? `${change.area} · ` : ""}
                  {newest.version} · {formatDate(newest.date)}
                </footer>
              </article>
            ))}
          </div>
        ) : null}
        <div className="wn-more" data-reveal>
          <a href="/changelog/" className="btn btn-secondary">
            Read the full changelog
          </a>
          {total ? <span>{total === 1 ? "1 change so far" : `${total} changes and counting`}</span> : null}
        </div>
      </div>
    </section>
  );
}
