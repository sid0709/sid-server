// The sid command, for scripts, tests, CI and coding agents.

import type { Metadata } from "next";
import CopyButton from "../../components/site/CopyButton";
import JsonLd from "../../components/site/JsonLd";
import PageHead from "../../components/site/PageHead";
import { breadcrumbs, pageMeta } from "../../lib/seo";

export const metadata: Metadata = pageMeta({
  title: "The sid command for scripts, tests and AI agents",
  description: "Drive the Sid browser from scripts, CI and coding agents with the sid command: launch a clean browser, attach Playwright over CDP, and read pages as JSON.",
  path: "/developers/",
});

const RECIPES = [
  ["Run your tests", "A clean Sid for one command. The exit code is your command’s.", "sid launch -- ./run-my-tests.sh"],
  ["Attach Playwright", "Chromium DevTools on this computer only. Off unless you ask.", "sid launch --cdp -- node t.js"],
  ["Drive a page", "Read it, number its controls, click one, take a picture.", 'sid read\nsid map\nsid click "More information"\nsid shot --out page.png'],
];

const PROMISES = [
  ["You allow it first", "A program must be allowed by you before it uses your open Sid."],
  ["You can always see it", "A banner with a Stop button stays while a program is connected."],
  ["Made for machines", "JSON output and fixed exit codes."],
  ["Not built yet", "Headless mode, and the command on Windows."],
];

export default function Page() {
  return (
    <main id="main-content">
      <PageHead title="For developers" lead="The sid command runs Sid from scripts, tests, CI and coding agents. It never downloads Chrome or Chromium." />
      {RECIPES.map(([title, what, command]) => (
        <section key={title} className="wrap">
          <div className="split">
            <div>
              <h2>{title}</h2>
              <p>{what}</p>
              <p>
                <CopyButton value={command!} />
              </p>
            </div>
            <pre className="command">
              <code>{command}</code>
            </pre>
          </div>
        </section>
      ))}
      <div className="wrap">
        <div className="facts">
          {PROMISES.map(([title, what]) => (
            <p key={title}>
              <strong>{title}</strong>
              <span>{what}</span>
            </p>
          ))}
        </div>
      </div>
      <JsonLd data={breadcrumbs([["Developers", "/developers/"]])} />
    </main>
  );
}
