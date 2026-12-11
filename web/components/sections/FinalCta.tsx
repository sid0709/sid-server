// Download and Release notes go to sid-releases, the public repository the app updates itself from: `latest/download/<file>`
// always names the newest release, because every release carries the same file names. Nothing is fetched by this page
// (it makes no request that leaves the origin); the browser only follows the link when someone clicks. Docs and GitHub
// still point at anchors that do not exist yet (as in the design): replace them when those addresses are decided.

const RELEASES = "https://github.com/sid0709/sid-releases/releases";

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
          <a href={`${RELEASES}/latest/download/SID-macos-arm64.dmg`} className="btn btn-primary btn-lg" rel="noopener">
            Download Sid
            <svg className="arrow" width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path d="M3 8h9M8.5 4 12.5 8l-4 4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
            </svg>
          </a>
        </div>
        <p className="final-note">For Mac with Apple silicon, macOS 13 or later. Signed and notarized by Apple.</p>
        <div className="final-links">
          <a href="#docs">Docs</a>
          <a href={`${RELEASES}/latest`} rel="noopener">Release notes</a>
          <a href="#github">GitHub</a>
        </div>
      </div>
    </section>
  );
}
