// Privacy and sync: a record followed from one device to another, how the keys are made, what the server can see,
// where the protection stops, and what the browser and the agent do with your data.

import type { Metadata } from "next";
import KeysDiagram from "../../components/diagrams/KeysDiagram";
import SyncDiagram from "../../components/diagrams/SyncDiagram";
import JsonLd from "../../components/site/JsonLd";
import { breadcrumbs, pageMeta } from "../../lib/seo";

export const metadata: Metadata = pageMeta({
  title: "Private browser with encrypted sync",
  description: "How Sid encrypts bookmarks, history, passwords and tabs before they leave your computer, what the sync server can and cannot see, and what Sid blocks from the first launch.",
  path: "/security/",
});

const SEEN = [
  ["Your email address", "Your password, account key or recovery key"],
  ["Device names, platforms and when each was last seen", "Any address, page title or user name"],
  ["Which kinds of data exist and how many records", "Any saved password or setting value"],
  ["Padded sizes, write times and deletions", "Which page a record is about"],
  ["Your network address while a request is handled", "Where a tab you send leads"],
];

const PROTECTIONS = [
  ["Ads and trackers", "EasyList and EasyPrivacy, updated daily, with a switch per site", "On"],
  ["Cookie banners", "Hidden for you", "On"],
  ["Third-party cookies", "Sites cannot follow you with them", "Blocked"],
  ["Analytics", "No usage data is collected", "None"],
  ["Tor windows", "Route a window through the Tor network. This is not Tor Browser and does not resist fingerprinting.", "Optional"],
  ["HTTPS-only", "Upgrades every connection it can", "Optional"],
  ["Secure DNS", "Cloudflare, Google or Quad9", "Optional"],
  ["Proxy per profile", "HTTP, HTTPS or SOCKS5", "Optional"],
];

export default function Page() {
  return (
    <main id="main-content">
      <header className="hero">
        <h1>Encrypted before it leaves your computer</h1>
        <p className="lead">Sid syncs your bookmarks, history, passwords, tabs and settings between your devices, encrypted on your device. Turn on end-to-end encryption and the server in the middle cannot read them.</p>
      </header>

      <section className="band gap">
        <h2>Follow one record</h2>
        <p className="sub">With end-to-end encryption on. Press “Try tampering” to see what happens when the server changes what it holds.</p>
        <SyncDiagram />
      </section>

      <section className="prose">
        <h2>End-to-end encryption is your choice</h2>
        <p>With Google, Apple or Microsoft, signing in is enough on a new device: Sid keeps a sealed copy of your account key and hands it over. It also means that Sid, or someone who gets into that account, could read what you sync.</p>
        <p>Turn on <strong>End-to-end encryption</strong> in Settings &gt; Sid Account and Sid deletes its copy: only your devices and your recovery key hold the key, and a new device needs one of them. With an email and password, sync is always end-to-end encrypted.</p>

        <h2>How a record is sealed</h2>
        <p>Every bookmark, history entry, password or setting is turned into its own sealed record with XChaCha20-Poly1305, using a key derived from your account key for that kind of data. The record is padded to fixed steps of 64 bytes first, so a short entry and a slightly longer one look the same size.</p>
        <p>The seal also covers which account, which collection and which record it is, when it was written, and whether it is a deletion. A server that moves a record, puts an old version back under a new date or invents a deletion produces something your devices cannot open, and they keep what they already had.</p>
        <p>Pages you send to another device are sealed to that device’s own key.</p>
      </section>

      <section className="band gap">
        <h2>Your password never leaves your device</h2>
        <p className="sub">Four steps. Press one to hold it.</p>
        <KeysDiagram />
      </section>

      <section className="prose first">
        <p>Your password is stretched with Argon2id (64 MB of memory, three passes) into a master key, which splits into a sign-in key and a wrapping key. The account key that actually encrypts your data is 32 random bytes made on your device, and it is stored only in locked form.</p>
        <p>
          At sign-up you are shown a recovery key once. It can unlock the account if you forget the password. <strong>If you lose both, nobody can read your data, including us.</strong>
        </p>
        <h3>Adding a device</h3>
        <p>With a password account you sign in. With a Google or Apple account, signing in is enough while end-to-end encryption is off. With it on, the new device gets the account key from a device you already use, after you check that both show the same six digits, or from your recovery key. The server cannot slip its own device in: the digits would not match.</p>
      </section>

      <section className="prose w9">
        <h2>What the server can and cannot see with end-to-end encryption on</h2>
        <div className="table-wrap">
          <table className="table">
            <thead>
              <tr>
                <th scope="col">It can see</th>
                <th scope="col">It cannot see</th>
              </tr>
            </thead>
            <tbody>
              {SEEN.map(([can, cannot]) => (
                <tr key={can}>
                  <td>{can}</td>
                  <td>{cannot}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <h3>Where the protection stops</h3>
        <ul>
          <li>A device that is already compromised can read what you can.</li>
          <li>A hostile server could withhold records, or show a brand-new device an older copy.</li>
          <li>With end-to-end encryption off, Sid itself, and whoever can sign in to your Google, Apple or Microsoft account, can read what you sync.</li>
          <li>Turning end-to-end encryption on deletes Sid&apos;s copy of your key. It does not change the key.</li>
          <li>Changing your password does not change the account key. If someone already copied that key, make a new account.</li>
        </ul>
      </section>

      <section className="prose w9">
        <h2>While you browse</h2>
        <div className="table-wrap">
          <table className="table min-560">
            <thead>
              <tr>
                <th scope="col">Protection</th>
                <th scope="col">What it does</th>
                <th scope="col">Out of the box</th>
              </tr>
            </thead>
            <tbody>
              {PROTECTIONS.map(([name, what, state]) => (
                <tr key={name}>
                  <th scope="row">{name}</th>
                  <td>{what}</td>
                  <td>{state}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>

      <section className="prose end">
        <h2>When the agent works</h2>
        <p>The agent needs a model, and the model is not on your computer. Your request, what Sid sees on the page and the memories you have saved go to the provider you chose: OpenRouter, OpenAI, or your Claude or ChatGPT plan.</p>
        <p>Values in the Key Vault are the exception. Sid types them itself, never sends them to the model, and paints them over in the screenshots the model sees. Private windows keep no diary and no memory, and a web page can never write to memory.</p>
        <p>
          Crash reports leave your computer only if you say yes. <a href="/privacy/">Read the privacy policy</a>
        </p>
      </section>
      <JsonLd data={breadcrumbs([["Privacy and sync", "/security/"]])} />
    </main>
  );
}
