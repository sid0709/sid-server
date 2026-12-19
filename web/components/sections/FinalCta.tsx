// The download is the file this site serves itself (/downloads/, put there with each release: docs/deploy-vps.md), so
// the page makes no request that leaves the origin. Release notes are the changelog page. Docs and GitHub still point at
// anchors that do not exist yet (as in the design): replace them when those addresses are decided.
import DownloadInfo from "./DownloadInfo";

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
          <a href="/downloads/SID-macos-arm64.dmg" className="btn btn-primary btn-lg" download>
            Download Sid
            <svg className="arrow" width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path d="M3 8h9M8.5 4 12.5 8l-4 4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
            </svg>
          </a>
        </div>
        <p className="final-note">For Mac with Apple silicon, macOS 13 or later. Signed and notarized by Apple.</p>
        <DownloadInfo />
        <div className="final-links">
          <a href="#docs">Docs</a>
          <a href="/changelog/">Changelog</a>
          <a href="#github">GitHub</a>
        </div>
      </div>
    </section>
  );
}
