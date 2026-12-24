// Both downloads, the first steps, and what changed in the release.

import type { Metadata } from "next";
import Link from "next/link";
import DownloadPanels from "../../components/download/DownloadPanels";
import JsonLd from "../../components/site/JsonLd";
import PageHead from "../../components/site/PageHead";
import downloads from "../../content/downloads.json";
import { releases } from "../../lib/changelog";
import { application, breadcrumbs, pageMeta } from "../../lib/seo";

export const metadata: Metadata = pageMeta({
  title: "Download Sid for Mac and Windows",
  description: "Download Sid, the free web browser with a built-in AI agent, for Macs with Apple silicon and for 64-bit Windows. Works without an account.",
  path: "/download/",
});

export default function Page() {
  const released = releases.find((r) => r.version === downloads.mac.version) ?? releases[0];
  return (
    <main id="main-content">
      <PageHead title="Download Sid" lead="Free for macOS and Windows. It works without an account." />
      <section className="wrap">
        <DownloadPanels />
        <p className="under">Linux builds from source but has no package yet. The iPhone and iPad app is not on the App Store yet.</p>
      </section>
      {released && (
        <section className="wrap" style={{ marginTop: 56 }}>
          <div className="more">
            <h2>New in {released.version}</h2>
            <ul>
              {released.changes.slice(0, 4).map((change) => (
                <li key={change.title}>{change.title}.</li>
              ))}
            </ul>
            <p style={{ marginTop: 16 }}>
              <Link href="/changelog/">Read the full changelog</Link>
            </p>
          </div>
        </section>
      )}
      <JsonLd data={application({ mac: downloads.mac.version, windows: downloads.windows.version })} />
      <JsonLd data={breadcrumbs([["Download", "/download/"]])} />
    </main>
  );
}
