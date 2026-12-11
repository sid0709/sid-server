// The three links below point at anchors that do not exist yet (as in the design): replace them with the real
// download, docs, release-notes and GitHub addresses when those are decided.

export default function FinalCta() {
  return (
    <section id="download" className="final-cta">
      <div className="cta-glow" aria-hidden="true"></div>
      <div className="container" data-reveal>
        <h2 aria-label="Sid will make you another Sid...">
          <span aria-hidden="true">
            Sid will make you
            <br />
            <span className="grad">another</span>{" "}
            <span className="echo" data-text="Sid">
              Sid
            </span>
            <span className="dots">
              <i>.</i>
              <i>.</i>
              <i>.</i>
            </span>
          </span>
        </h2>
        <div className="hero-ctas">
          <a href="#download-sid" className="btn btn-primary btn-lg">
            Download Sid
            <svg className="arrow" width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path d="M3 8h9M8.5 4 12.5 8l-4 4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
            </svg>
          </a>
        </div>
        <div className="final-links">
          <a href="#docs">Docs</a>
          <a href="#release-notes">Release notes</a>
          <a href="#github">GitHub</a>
        </div>
      </div>
    </section>
  );
}
