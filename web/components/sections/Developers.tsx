import { vars } from "../../lib/css";
import ControlBanner from "./ControlBanner";
import Terminal from "./Terminal";

export default function Developers() {
  return (
    <section id="developers">
      <div className="container">
        <div className="section-head" data-reveal>
          <span className="eyebrow">FOR DEVELOPERS &amp; AGENTS</span>
          <h2>
            The <span className="grad">sid</span> command.
          </h2>
          <p className="section-lead">
            Launch isolated test runs, drive the browser you already use, expose MCP tools, or attach Playwright. Sid is
            the only browser that runs — it never downloads Chrome.
          </p>
        </div>

        <div className="dev-grid">
          <div data-reveal>
            <Terminal />
          </div>

          <div className="dev-cards">
            <article className="card" data-spot data-reveal style={vars({ "--d": 1 })}>
              <h3>Explicit permission + visible control banner</h3>
              <p>
                Other programs must be allowed by you first. While connected, Sid pins a banner across the window with
                a Stop button.
              </p>
              <ControlBanner />
            </article>

            <article className="card" data-spot data-reveal style={vars({ "--d": 2 })}>
              <h3>sid:// internal pages &amp; Playwright attach</h3>
              <p>
                Inspect profiles, skills, flags, and diagnostics via <span className="mono-inline">sid://</span> pages,
                and attach Playwright to Sid&apos;s Chromium debugging port. Sid is the only browser that runs. It never
                downloads Chrome.
              </p>
            </article>
          </div>
        </div>
      </div>
    </section>
  );
}
