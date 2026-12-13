import { vars } from "../../lib/css";
import ThemedPhone from "../preview/phone/ThemedPhone";

// Three screens of Sid for iPhone as the app draws them (components/preview/phone), each one live: the new tab, the tab
// switcher, and Sid's sheet over a page.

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
            haptics, and quick handoff to your Mac or iPad. The phones below are the app&apos;s own screens: tap them.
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
              <ThemedPhone active={1} view="tabs" />
            </div>
            <div className="phone-caption">
              <strong>Card-style tab switcher</strong>
              <span>Every tab as a card: tap one to open it, × to close it, + for a new tab.</span>
            </div>
          </div>

          <div className="phone-wrap" data-reveal style={vars({ "--d": 2 })}>
            <div className="mobile-phone">
              <ThemedPhone active={1} view="sid" />
            </div>
            <div className="phone-caption">
              <strong>Sid on the page you&apos;re on</strong>
              <span>A three-line summary, or pick an area of the page and ask about it.</span>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
