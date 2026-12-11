import FitToWidth from "../FitToWidth";
import { DEMO_HEIGHT, DEMO_WIDTH } from "./demoSize";
import HeroDemo from "./HeroDemo";
import HeroPointer from "./HeroPointer";

export default function Hero() {
  return (
    <section className="hero">
      <HeroPointer />
      <div className="container">
        <div className="hero-top">
          <h1 aria-label="Sid will make you another Sid...">
            <span className="h1-line" aria-hidden="true">
              Sid will
            </span>
            <span className="h1-line" aria-hidden="true">
              make you
            </span>
            <span className="h1-line" aria-hidden="true">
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
          </h1>

          <div className="hero-side">
            <p className="hero-explain">
              Sid is a browser that learns how you work, remembers what you give it, and then does your browsing for
              you, like a second you.
            </p>
            <p className="hero-desc">
              Sid is a fast, private, tabbed browser for Mac, Windows, Linux, iPhone and iPad (Android also exists in
              the codebase). It has an AI agent built in that can read pages, fill forms, click, type and finish tasks
              while you watch and stay in control.
            </p>
            <div className="hero-ctas">
              <a href="#download" className="btn btn-primary">
                Download Sid
                <svg className="arrow" width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <path d="M3 8h9M8.5 4 12.5 8l-4 4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
                </svg>
              </a>
              <a href="#agent" className="btn btn-secondary">
                See what it does
              </a>
            </div>
            <div className="hero-os-note">Desktop &amp; iOS · Rust core · Free to use</div>
          </div>
        </div>

        <FitToWidth width={DEMO_WIDTH} height={DEMO_HEIGHT}>
          <HeroDemo />
        </FitToWidth>
      </div>
    </section>
  );
}
