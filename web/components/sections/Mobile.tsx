import { vars } from "../../lib/css";

export default function Mobile() {
  return (
    <section id="mobile" className="tight-top">
      <div className="container">
        <div className="section-head" data-reveal>
          <span className="eyebrow">IPHONE &amp; IPAD</span>
          <h2>
            Feels native <span className="grad">in one hand.</span>
          </h2>
          <p className="section-lead">
            A card-style tab switcher that zooms a tab open, Home Screen and Lock Screen widgets, page change watching,
            haptics, and quick handoff to your Mac or iPad.
          </p>
        </div>

        <div className="phones-row">
          <div className="phone-wrap" data-reveal style={vars({ "--d": 0, "--float": "0s" })}>
            <div className="phone-frame" role="img" aria-label="iPhone card-style tab switcher mockup">
              <div className="dynamic-island"></div>
              <div className="phone-card-stack">
                <div className="phone-tab-card focused">
                  <div className="phone-card-row">
                    <strong>Sid Guide</strong>
                    <span className="address-pill">Zoom</span>
                  </div>
                  <span className="phone-url">sid.browser/docs</span>
                  <div className="phone-preview"></div>
                </div>
                <div className="phone-tab-card">
                  <strong>Flight Check-in</strong>
                  <span className="phone-url">airline.example · Watched</span>
                </div>
                <div className="phone-tab-card">
                  <strong>Reading List</strong>
                  <span className="phone-url">article.example · Reader</span>
                </div>
              </div>
              <div className="phone-bottom-bar">
                <span>3 tabs</span>
                <span className="accent-text">+ New Tab</span>
                <span>Handoff</span>
              </div>
            </div>
            <div className="phone-caption">
              <strong>Card-style tab switcher</strong>
              <span>Tap any card and it zooms open with subtle haptics.</span>
            </div>
          </div>

          <div className="phone-wrap phone-raised" data-reveal style={vars({ "--d": 1, "--float": "-2s" })}>
            <div className="phone-frame" role="img" aria-label="iPhone pull-down action picker and page watch mockup">
              <div className="dynamic-island"></div>
              <div className="phone-card-stack">
                <div className="phone-tab-card focused">
                  <div className="phone-card-row">
                    <strong>Pull-down picker</strong>
                    <span className="status-chip">Haptics</span>
                  </div>
                  <div className="picker-grid">
                    <div className="field-mock">Translate</div>
                    <div className="field-mock">Share Ext</div>
                    <div className="field-mock filled">Watch Region</div>
                    <div className="field-mock">Send to Mac</div>
                  </div>
                </div>
                <div className="phone-tab-card">
                  <strong>Watching price block</strong>
                  <span className="phone-url">Sid checks this region and alerts you when it changes.</span>
                </div>
              </div>
              <div className="phone-bottom-bar">
                <span>store.example</span>
                <span className="accent-text">Watching</span>
              </div>
            </div>
            <div className="phone-caption">
              <strong>Watch &amp; pull-down picker</strong>
              <span>Watch a whole page or part of it, translate, share, or hand off to Mac.</span>
            </div>
          </div>

          <div className="phone-wrap" data-reveal style={vars({ "--d": 2, "--float": "-4s" })}>
            <div
              className="phone-frame"
              role="img"
              aria-label="iPhone Home Screen widget, Lock Screen widget, and Share Extension mockup"
            >
              <div className="dynamic-island"></div>
              <div className="phone-card-stack">
                <div className="phone-tab-card focused widget-card">
                  <span className="widget-label">HOME SCREEN WIDGET</span>
                  <strong>Sid Quick Search &amp; Watch</strong>
                  <span className="phone-url">2 watched pages · 0 new alerts</span>
                </div>
                <div className="phone-tab-card">
                  <span className="widget-label muted">LOCK SCREEN WIDGET</span>
                  <span>Hand off to MacBook Pro →</span>
                </div>
                <div className="phone-tab-card">
                  <strong>Share extension</strong>
                  <span className="phone-url">Send any link into Sid Vault or summarize immediately.</span>
                </div>
              </div>
              <div className="phone-bottom-bar">
                <span>iOS · iPadOS</span>
                <span>WebKit</span>
              </div>
            </div>
            <div className="phone-caption">
              <strong>Widgets, Share &amp; Handoff</strong>
              <span>Home Screen and Lock Screen widgets, Share Extension, and instant handoff.</span>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
