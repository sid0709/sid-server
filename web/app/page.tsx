// The overview: what Sid is, what it does, how it keeps you in control and your data private, and how it scores.

import type { Metadata } from "next";
import Link from "next/link";
import AgentLoop from "../components/diagrams/AgentLoop";
import SyncDiagram from "../components/diagrams/SyncDiagram";
import SidShow from "../components/sidwindow/SidShow";
import JsonLd from "../components/site/JsonLd";
import downloads from "../content/downloads.json";
import { benchmarks, dollars, percent, voyager, voyagerRun } from "../lib/benchmarks";
import { day } from "../lib/format";
import { application } from "../lib/seo";
import { DOWNLOADS } from "../lib/site";

export const metadata: Metadata = { alternates: { canonical: "/" } };

const run = voyagerRun;

export default function Page() {
  return (
    <main id="main-content" className="long">
      <header className="hero">
        <p className="date">
          <time dateTime="2026-12-24">December 24, 2026</time>
        </p>
        <h1>Introducing Sid, a browser with an agent built in</h1>
        <div className="row">
          <a className="btn btn-solid" href={DOWNLOADS.mac} download>
            Download for Mac
          </a>
          <a className="btn btn-solid" href="/download/#windows">
            Download for Windows
          </a>
          <Link className="btn" href="/benchmarks/">
            Benchmarks
          </Link>
        </div>
      </header>

      <div className="prose first">
        <p>Sid is a web browser for Mac and Windows with an AI agent inside it. You tell it what you need, such as booking a meeting, comparing three campaigns or filling a vendor form from two quotes, and it does the work in your own tabs, where you can watch, stop it, or take over.</p>
        <p>Most of the web was built for people clicking through it. An agent that runs somewhere else has to sign in again, cannot see what you have open, and leaves you to trust a summary of what it did. Sid is the browser itself: the agent uses the same pages, sign-ins and extensions you do, and asks before anything that commits you.</p>
        <p>This page explains how Sid works, what it is allowed to do, how your data is protected, what it costs to run, and how well it does on public benchmarks.</p>
        <div className="summary">
          <strong>In short</strong>
          <ul>
            <li>The agent works in your real tabs, on sites where you are already signed in.</li>
            <li>Four permission modes set how far it goes before asking.</li>
            <li>Bring an OpenRouter or OpenAI key, or use a Claude or ChatGPT plan.</li>
            <li>
              {percent(voyager, run.reviewed)} on the WebVoyager tasks judged so far ({run.reviewedOf} of {voyager.tasks}), at {dollars(run.costPerTask)} a task on average.<a href="#notes">¹</a>
            </li>
            <li>Sync is encrypted on your device. Turn on end-to-end encryption and the server cannot read it.</li>
          </ul>
        </div>
      </div>

      <figure className="window">
        <SidShow errand="meet" />
        <figcaption>Sid finds a free half hour and stops before booking it. Press the button on its card. The calendar and people are made up.</figcaption>
      </figure>

      <section className="prose">
        <h2>What you can ask it to do</h2>
        <p>Anything you would do by hand in a browser is fair game. Three examples from our demos show the shape of it.</p>
        <h3>Booking a meeting</h3>
        <p>“Book 30 minutes this Thursday with Sarah and David.” Sid ticks the two colleagues’ calendars, finds 10:00 free for all three, writes the invite with an agenda, and stops. Nothing is saved until you say so. After you do, it opens the event again to check that both guests are on it.</p>
        <h3>Comparing across sites</h3>
        <p>“Compare the holiday campaigns of three brands.” Sid searches, reads each campaign page, pulls out the channel, audience and offer, and builds a table in a spreadsheet. Reading needs no permission, so it runs straight through, and each fact can be traced to the page it came from.</p>
        <h3>Planning a trip</h3>
        <p>
          “Plan a trip for two to Tokyo, Kyoto and Paris. Don’t buy anything.” Sid searches refundable flights first, picks places to stay, puts ten days in order with prices, then hands the booking page back to you. <Link href="/showcase/">See all three, step by step.</Link>
        </p>
      </section>

      <section className="prose">
        <h2>How the agent works</h2>
        <p>Sid’s agent is a loop. At each step it looks at the page two ways, a map of everything that can be clicked or typed into and a picture of the screen. A driving model decides the next actions, Sid performs them as real clicks and keystrokes, and quick separate checks confirm what happened before it goes on. When a step gets stuck, a stronger model can take it.</p>
      </section>
      <div className="band">
        <AgentLoop />
      </div>
      <div className="prose first">
        <p>Clicking through a site is the slowest way to get anything done, so Sid looks for faster ways first and drives the page only when it has to:</p>
        <div className="table-wrap">
          <table className="table">
            <thead>
              <tr>
                <th scope="col">Tried in this order</th>
                <th scope="col">What it means</th>
              </tr>
            </thead>
            <tbody>
              <tr><th scope="row">1. A direct call</th><td>A connected app, or the session you are already signed in with.</td></tr>
              <tr><th scope="row">2. Reading out of sight</th><td>Up to 40 pages at once, whole.</td></tr>
              <tr><th scope="row">3. Web search</th><td>To find the page that answers.</td></tr>
              <tr><th scope="row">4. Driving the page</th><td>Clicking and typing, one look at a time.</td></tr>
            </tbody>
          </table>
        </div>
        <p>Built-in skills teach it sites people use every day, including Gmail, Google Docs and Sheets, Slack, X, Notion and YouTube, through the sign-in you already have. Other apps connect through MCP servers.</p>
      </div>

      <section className="prose">
        <h2>You stay in control</h2>
        <p>Some clicks do more than click. Sid marks each one that sends, pays, posts, deletes, creates an account, or agrees to something in your name, and your settings decide whether it may go out. Above that, you choose one of four modes:</p>
        <div className="table-wrap">
          <table className="table">
            <thead>
              <tr>
                <th scope="col">Mode</th>
                <th scope="col">What Sid does</th>
              </tr>
            </thead>
            <tbody>
              <tr><th scope="row">Read only</th><td>Reads, scrolls, opens and searches. Never clicks, types or sends.</td></tr>
              <tr><th scope="row">Ask first</th><td>Asks before it agrees, certifies, submits or signs up for you, and remembers a yes for that site.</td></tr>
              <tr><th scope="row">Step by step</th><td>Checks with you before each important step.</td></tr>
              <tr><th scope="row">Auto</th><td>You hand it every decision. What you write is the only limit.</td></tr>
            </tbody>
          </table>
        </div>
        <p>When a form asks for something Sid does not know about you, it does not make it up. It asks with a short question card, and carries on with the rest meanwhile. While it works you can pause it, stop it or take over the tab.</p>
        <h3>Secrets it can use but never read</h3>
        <p>Card numbers and tokens go in the Key Vault. Each key is something the agent can use by name, only where you allow. Sid types the value itself; the model never receives it, and it is painted over in the screenshots the model sees.</p>
        <h3>It remembers what you tell it</h3>
        <p>Preferences you mention are kept in the Memory Vault and shown to you as they are saved, with undo. A diary summarizes what you asked for each day. Routines run a task on a schedule, and reminders bring things back. Pages can never write to memory, and private windows keep nothing.</p>
      </section>

      <section className="prose">
        <h2>Your data, encrypted before it leaves</h2>
        <p>Bookmarks, history, saved passwords, tabs and settings are sealed on your device with a key the server never has. It stores them, passes them to your other devices, and cannot open them.</p>
      </section>
      <div className="band">
        <SyncDiagram />
        <p className="band-link">
          <Link href="/security/">How the keys work, and where the protection stops</Link>
        </p>
      </div>

      <section className="prose">
        <h2>Your model, your cost</h2>
        <p>
          Sid is free. The model that drives the agent is yours to choose, and you pay its provider directly, or use a plan you already have. On our latest WebVoyager run, with DeepSeek Flash, a task cost {dollars(run.medianCost)} at the median and {dollars(run.costPerTask)} on average; the most expensive one cost {dollars(run.maxCost)}.
        </p>
        <div className="table-wrap">
          <table className="table">
            <thead>
              <tr>
                <th scope="col">Way to run it</th>
                <th scope="col">What you pay</th>
              </tr>
            </thead>
            <tbody>
              <tr><th scope="row">OpenRouter or OpenAI key</th><td>Per use, to the provider</td></tr>
              <tr><th scope="row">Claude plan, through Claude Code</th><td>Your subscription</td></tr>
              <tr><th scope="row">ChatGPT plan, through Codex</th><td>Your subscription (not yet tested)</td></tr>
            </tbody>
          </table>
        </div>
      </section>

      <section className="prose">
        <h2>How well it does</h2>
        <p>We score the Sid app itself on the public tests other browser agents publish. So far each run covers part of a test.</p>
        <div className="table-wrap">
          <table className="table">
            <thead>
              <tr>
                <th scope="col">Benchmark</th>
                <th scope="col">Tasks judged</th>
                <th scope="col">Sid</th>
                <th scope="col">Best published, full set</th>
              </tr>
            </thead>
            <tbody>
              {benchmarks.boards.map((b) =>
                b.sid ? (
                  <tr key={b.id}>
                    <th scope="row">{b.name}</th>
                    <td>
                      {b.sid.reviewedOf} of {b.tasks}
                    </td>
                    <td>
                      <strong>{percent(b, b.sid.reviewed!)}</strong>
                    </td>
                    <td>{percent(b, b.published[0]!.score)}</td>
                  </tr>
                ) : null,
              )}
            </tbody>
          </table>
        </div>
        <p>
          <Link href="/benchmarks/">How each number was reached</Link>
        </p>
      </section>

      <section className="prose">
        <h2>A complete browser first</h2>
        <p>
          The desktop engine is Chromium, so Chrome Web Store extensions install as usual. Tabs can be vertical or on top, grouped, saved into workspaces and split side by side. Ads, trackers, cookie banners and third-party cookies are blocked from the first launch, and Sid sends no analytics. <Link href="/compare/">Compare it with other browsers.</Link>
        </p>
        <p>
          For developers, the <strong>sid</strong> command drives the browser from tests, CI and coding agents, on macOS and Linux. <Link href="/developers/">See how.</Link>
        </p>
      </section>

      <section className="prose">
        <h2>Availability</h2>
        <p>
          Sid {downloads.mac.version} is available for Macs with Apple silicon (macOS 13 or later), signed and notarized. Sid {downloads.windows.version} for 64-bit Windows has a setup program that installs it for your account. There is no Linux package yet, and the iPhone app is not on the App Store.
        </p>
        <p>
          <Link className="btn btn-solid" href="/download/">
            Download Sid
          </Link>
        </p>
      </section>

      <div className="footnotes" id="notes">
        <p>
          1. Best recorded result on each test, from the runs of {day(run.date)} (Sid {run.version}, a development build newer than the Mac release; {run.model}; judge {run.judge}): failed tasks were run again, verdicts were reviewed by hand, and tasks that could not be judged, or that ended waiting for a person, are left out. Sid’s runs cover part of each test, so they are not directly comparable with full-set scores. Published scores are from leaderboard.steel.dev and odysseysbench.com; several are reported by their own makers. Costs are model costs only.
        </p>
      </div>
      <JsonLd data={application({ mac: downloads.mac.version, windows: downloads.windows.version })} />
    </main>
  );
}
