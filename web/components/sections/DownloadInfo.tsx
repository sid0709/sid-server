"use client";

import { useEffect, useState } from "react";

// What is on the download server right now, from /downloads/latest.json (the file that goes up with each release, see
// docs/deploy-vps.md). The page makes no request to anyone else. Where the file is not there (a local preview) the card
// still gives the steps and says nothing about the version.
type Latest = { version: string; size: number; sha256: string; date: string; file: string };

function megabytes(bytes: number) {
  return `${Math.round(bytes / 1_000_000)} MB`;
}

export default function DownloadInfo() {
  const [latest, setLatest] = useState<Latest | null>(null);

  useEffect(() => {
    const controller = new AbortController();
    fetch("/downloads/latest.json", { cache: "no-store", signal: controller.signal })
      .then((response) => (response.ok ? response.json() : Promise.reject(new Error(String(response.status)))))
      .then((body: Partial<Latest>) => {
        if (typeof body.version === "string" && typeof body.sha256 === "string" && typeof body.size === "number") {
          setLatest(body as Latest);
        }
      })
      .catch(() => {});
    return () => controller.abort();
  }, []);

  return (
    <div className="dl-card" data-reveal>
      {latest ? (
        <>
          <h3>This download</h3>
          <ul className="dl-facts">
            <li>
              Sid <strong>{latest.version}</strong>
            </li>
            <li>
              <strong>{megabytes(latest.size)}</strong>
            </li>
            <li>
              Released <strong>{latest.date}</strong>
            </li>
            <li>
              <strong>{latest.file}</strong>
            </li>
          </ul>
          <h3>SHA-256</h3>
          <code>{latest.sha256}</code>
        </>
      ) : null}
      <h3>Install</h3>
      <ol>
        <li>Open the downloaded <strong>SID-macos-arm64.dmg</strong>.</li>
        <li>Drag <strong>Sid</strong> onto <strong>Applications</strong>.</li>
        <li>Open Sid from Applications. It was signed with a Developer ID and checked by Apple, so macOS opens it without a warning about the developer.</li>
      </ol>
      <h3>Check the file (optional)</h3>
      <code>shasum -a 256 ~/Downloads/SID-macos-arm64.dmg</code>
    </div>
  );
}
