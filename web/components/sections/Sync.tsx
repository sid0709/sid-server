import { vars } from "../../lib/css";
import SyncLive from "./SyncLive";

const flow = [
  { title: "Sealed on your iPhone", text: "Your tab is encrypted on the device with a key the server never has." },
  { title: "Held as ciphertext", text: "The sync service stores and relays it. It cannot read it." },
  { title: "Opened on your Mac", text: "Your other device decrypts it and the tab appears." },
];

const facts = [
  {
    title: "Encrypted before it leaves",
    text: "Bookmarks, history, passwords, autofill, open tabs, settings, extensions and your reading list are encrypted on the device. A copy of the server's database shows email addresses, device names and sizes, not what you saved.",
  },
  {
    title: "Send a tab to another device",
    text: "Send-tab is sealed to the target device's key. It arrives at once when the browser is open there, and waits up to seven days otherwise.",
  },
  {
    title: "Optional, and yours to run",
    text: "Sid works without an account. Sync appears when a server address is set in Settings > Account, and the server is one small Rust binary with a single SQLite file.",
  },
];

export default function Sync() {
  return (
    <section id="sync">
      <div className="container">
        <div className="section-head" data-reveal>
          <span className="eyebrow">SYNC · IPHONE ⇄ DESKTOP</span>
          <h2>
            Pick up where you <span className="grad">left off.</span>
          </h2>
          <p className="section-lead">
            Tabs, bookmarks, history and passwords follow you between your iPhone and your computer, sealed on the way.
            Send a page to the other device in one tap.
          </p>
        </div>

        <div className="sync-stage" data-reveal aria-label="A tab travelling from an iPhone to a Mac, encrypted">
          <div className="sync-device sync-phone">
            <div className="phone-frame phone-small" role="img" aria-label="iPhone sending a tab">
              <div className="dynamic-island"></div>
              <div className="phone-card-stack">
                <div className="phone-tab-card focused sync-send-card">
                  <div className="phone-card-row">
                    <strong>Flight Check-in</strong>
                    <span className="address-pill">Sent</span>
                  </div>
                  <span className="phone-url">airline.example</span>
                  <span className="sync-send-btn">Send to Mac</span>
                </div>
                <div className="phone-tab-card">
                  <strong>Reading List</strong>
                  <span className="phone-url">article.example · Reader</span>
                </div>
              </div>
            </div>
          </div>

          <div className="sync-beam" aria-hidden="true">
            <div className="beam-line"></div>
            <div className="beam-packet">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
                <rect x="5" y="11" width="14" height="9" rx="2" />
                <path d="M8 11V8a4 4 0 0 1 8 0v3" />
              </svg>
            </div>
            <div className="beam-server">
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
                <rect x="3" y="4" width="18" height="6" rx="2" />
                <rect x="3" y="14" width="18" height="6" rx="2" />
                <path d="M7 7h.01M7 17h.01" />
              </svg>
              <span>ciphertext only</span>
            </div>
          </div>

          <div className="sync-device sync-mac">
            <div className="browser-frame mac-small" role="img" aria-label="Mac receiving the tab">
              <div className="browser-topbar">
                <div className="traffic-lights" aria-hidden="true">
                  <span></span>
                  <span></span>
                  <span></span>
                </div>
                <div className="address-bar">
                  <span className="address-url">airline.example/check-in</span>
                </div>
              </div>
              <div className="mac-tabs">
                <span className="mac-tab current">Sid — Expense Claim</span>
                <span className="mac-tab">Travel Policy</span>
                <span className="mac-tab mac-newtab">
                  Flight Check-in <em>from iPhone</em>
                </span>
              </div>
              <div className="mac-page">
                <span className="skeleton w60"></span>
                <span className="skeleton w90"></span>
                <span className="skeleton w75"></span>
              </div>
            </div>
          </div>
        </div>

        <ol className="sync-flow" data-reveal>
          {flow.map((step, index) => (
            <li key={step.title} style={vars({ "--n": index })}>
              <span className="flow-num">{index + 1}</span>
              <div>
                <strong>{step.title}</strong>
                <span>{step.text}</span>
              </div>
            </li>
          ))}
        </ol>

        <div className="sync-details">
          <div className="sync-facts">
            {facts.map((fact, index) => (
              <article className="fact" key={fact.title} data-reveal style={vars({ "--d": index })}>
                <h3>{fact.title}</h3>
                <p>{fact.text}</p>
              </article>
            ))}
          </div>
          <SyncLive />
        </div>
      </div>
    </section>
  );
}
