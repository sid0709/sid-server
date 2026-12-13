import { vars } from "../../lib/css";
import ThemedPhone from "../preview/phone/ThemedPhone";

// Three screens of Sid for iPhone as the app draws them (components/preview/phone), each one live: the new tab, the
// lasso drawing itself round a paragraph (in the middle, raised: it is what this section is about), and the tab switcher.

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
            Circle any part of a page and ask Sid about it. Plus a card-style tab switcher that zooms a tab open, Home
            Screen and Lock Screen widgets, page change watching, haptics, and quick handoff to your Mac or iPad. The
            phones below are the app&apos;s own screens: tap them.
          </p>
        </div>

        <div className="phones-row">
          <div className="phone-wrap" data-reveal style={vars({ "--d": 0 })}>
            <div className="mobile-phone">
              <ThemedPhone />
            </div>
            <div className="phone-caption">
              <strong>New tab</strong>
              <span>Search from the bar at the bottom, open a site you use, or ask Sid.</span>
            </div>
          </div>

          <div className="phone-wrap phone-raised" data-reveal style={vars({ "--d": 1 })}>
            <div className="mobile-phone">
              <ThemedPhone active={1} view="lasso" />
            </div>
            <div className="phone-caption">
              <strong>Circle it, ask Sid</strong>
              <span>
                Draw a ring round any part of a page: Sid frames its text and offers Explain, a 3-line summary or your own
                question. Hold Sid&apos;s button to start the lasso anywhere.
              </span>
            </div>
          </div>

          <div className="phone-wrap" data-reveal style={vars({ "--d": 2 })}>
            <div className="mobile-phone">
              <ThemedPhone active={1} view="tabs" />
            </div>
            <div className="phone-caption">
              <strong>Card-style tab switcher</strong>
              <span>Every tab as a card: tap one to open it, × to close it, + for a new tab.</span>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
