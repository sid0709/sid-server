import { changes } from "../../lib/changelog-data";
import { KIND_LABEL, formatDate, countKinds, latestVersion } from "../../lib/changelog";

// The newest things Sid learned, from the same list as the changelog page (lib/changelog-data.ts): the latest few new
// features, each with what it does. Nothing is fetched.
const SHOWN = 6;

export default function WhatsNew() {
  const latest = changes.filter((change) => change.kind === "new" && change.note).slice(0, SHOWN);
  const counts = countKinds();
  return (
    <section id="whats-new" className="whats-new">
      <div className="container">
        <div className="section-head" data-reveal>
          <span className="eyebrow">WHAT&apos;S NEW</span>
          <h2>
            Sid changes <span className="grad">every day.</span>
          </h2>
          <p className="section-lead">
            Version {latestVersion()} is the newest. Here is what arrived last; the changelog has all {changes.length} changes
            since the first release, {counts.new} new things and {counts.fix} fixes, with a note on each.
          </p>
        </div>
        <div className="wn-grid" data-reveal>
          {latest.map((change) => (
            <article className="wn-card" key={`${change.date}-${change.title}`}>
              <span className={`cl-tag cl-tag-${change.kind}`}>{KIND_LABEL[change.kind]}</span>
              <h3>{change.title}</h3>
              <p>{change.note.length > 230 ? `${change.note.slice(0, 227).replace(/\s+\S*$/, "")}…` : change.note}</p>
              <footer>
                {change.area ? `${change.area} · ` : ""}
                {change.version ? `${change.version} · ` : ""}
                {formatDate(change.date)}
              </footer>
            </article>
          ))}
        </div>
        <div className="wn-more" data-reveal>
          <a href="/changelog/" className="btn btn-secondary">
            Read the full changelog
          </a>
          <span>{changes.length} changes and counting</span>
        </div>
      </div>
    </section>
  );
}
