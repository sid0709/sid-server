import { vars } from "../../lib/css";
import ShieldCard from "./ShieldCard";

const defaults = [
  ["EasyList + EasyPrivacy", "DAILY"],
  ["Cookie banners", "HIDDEN"],
  ["3rd-party cookies", "BLOCKED"],
  ["HTTPS-only", "OPTIONAL"],
  ["Secure DNS", "CF / GOOGLE / QUAD9"],
  ["Analytics & telemetry", "NONE"],
] as const;

const points = [
  {
    title: "Built-in ad, tracker & cookie-banner blocking",
    text: "EasyList and EasyPrivacy updated daily, with a fast per-site toggle and automatic cookie-banner hiding.",
  },
  {
    title: "Third-party cookies blocked from the start",
    text: "No tracking cookies allowed across sites out of the box.",
  },
  {
    title: "Optional HTTPS-only mode & secure DNS",
    text: "Upgrade connections automatically and choose Cloudflare, Google, or Quad9 DNS-over-HTTPS.",
  },
  {
    title: "Per-site permissions, pop-up blocking & sandbox",
    text: "Strict site permissions and isolated renderer processes.",
  },
  {
    title: "Per-profile proxy (HTTP, HTTPS, SOCKS5)",
    text: "Route each profile over its own proxy without affecting others.",
  },
  {
    title: "Delete data on quit, Touch ID lock, zero telemetry",
    text: "Lock Private windows with Touch ID on Mac, run a one-click safety check, and trust that Sid sends no analytics or remote collection.",
  },
];

export default function Privacy() {
  return (
    <section id="privacy" className="privacy-band">
      <div className="container">
        <div className="section-head" data-reveal>
          <span className="eyebrow">PRIVACY BY DEFAULT</span>
          <h2>
            Private before you <span className="grad">open Settings.</span>
          </h2>
          <p className="section-lead">
            Blocking, sandboxing, and zero remote collection are built into the browser core.
          </p>
        </div>

        {/* Dotted monospaced on/off strip */}
        <div className="dotted-strip" aria-label="Default privacy settings" data-reveal>
          {defaults.map(([name, value], index) => (
            <span className="mono-pill" key={name} style={vars({ "--i": index })}>
              {name} <strong>{value}</strong>
            </span>
          ))}
        </div>

        <div className="shields-grid">
          <ShieldCard />

          <ul className="privacy-list">
            {points.map((point, index) => (
              <li className="privacy-item" key={point.title} data-reveal style={vars({ "--d": index })}>
                <span className="privacy-bullet" aria-hidden="true">
                  ✓
                </span>
                <div>
                  <strong>{point.title}</strong>
                  <span>{point.text}</span>
                </div>
              </li>
            ))}
          </ul>
        </div>
      </div>
    </section>
  );
}
