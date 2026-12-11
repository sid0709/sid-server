import { vars } from "../../lib/css";
import ProfileDemo from "./ProfileDemo";

const vault = [
  { name: "passport_scan.pdf", kind: "PDF" },
  { name: "shipping_address.txt", kind: "TXT" },
  { name: "travel_rules.md", kind: "MD" },
];

const servers = [
  { name: "filesystem", state: "connected" },
  { name: "github-mcp", state: "connected" },
  { name: "local-db", state: "ready" },
];

export default function MakeItYours() {
  return (
    <section id="make-it-yours" className="tight-top">
      <div className="container">
        <div className="section-head" data-reveal>
          <span className="eyebrow">ANOTHER SID</span>
          <h2>
            Make it <span className="grad">yours.</span>
          </h2>
          <p className="section-lead">
            Store what you want Sid to remember, teach it your routines with plain markdown, connect local tools, and
            split every part of your life into separate profiles.
          </p>
        </div>

        <div className="bento">
          <article className="card bento-vault" data-spot data-reveal style={vars({ "--d": 0 })}>
            <h3>Memory Vault</h3>
            <p>
              Your notes, files, and saved answers live locally so the agent can fill forms and answer questions using
              only what you give it.
            </p>
            <div className="vignette">
              <div className="vignette-head">
                <strong>Saved in Vault</strong>
                <span className="mono-note">
                  <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" aria-hidden="true">
                    <rect x="5" y="11" width="14" height="9" rx="2" />
                    <path d="M8 11V8a4 4 0 0 1 8 0v3" />
                  </svg>
                  3 items · on this device
                </span>
              </div>
              <ul className="vault-files">
                {vault.map((file, index) => (
                  <li key={file.name} style={vars({ "--i": index })}>
                    <span className="file-kind">{file.kind}</span>
                    {file.name}
                  </li>
                ))}
              </ul>
            </div>
          </article>

          <article className="card bento-skills" data-spot data-reveal style={vars({ "--d": 1 })}>
            <h3>Skills (built-in + SKILL.md import)</h3>
            <p>Use built-in skills out of the box, or import your own repeatable tasks from plain SKILL.md files.</p>
            <div className="vignette code-vignette">
              <div className="code-file">SKILL.md</div>
              <pre>
                <code>
                  <span className="tok-h"># Expense Report</span>
                  {"\n"}
                  <span className="tok-n">1.</span> open the claims portal{"\n"}
                  <span className="tok-n">2.</span> match each PDF to a line item{"\n"}
                  <span className="tok-n">3.</span> <span className="tok-s">stop before submit</span>
                </code>
              </pre>
            </div>
          </article>

          <article className="card bento-mcp" data-spot data-reveal style={vars({ "--d": 1 })}>
            <h3>MCP servers as tools</h3>
            <p>
              Plug in Model Context Protocol servers so Sid can work alongside your local files, repos, issue trackers,
              or internal APIs.
            </p>
            <div className="vignette">
              <ul className="server-list">
                {servers.map((server) => (
                  <li key={server.name}>
                    <i className="status-dot" data-state={server.state} aria-hidden="true"></i>
                    <span>{server.name}</span>
                    <em>{server.state}</em>
                  </li>
                ))}
              </ul>
            </div>
          </article>

          <article className="card bento-profiles" data-spot data-reveal style={vars({ "--d": 2 })}>
            <h3>Multiple profiles</h3>
            <p>
              Each profile gets its own name, color, proxy, cookies, and browser identity—switch cleanly without mixing
              sessions.
            </p>
            <ProfileDemo />
          </article>
        </div>
      </div>
    </section>
  );
}
