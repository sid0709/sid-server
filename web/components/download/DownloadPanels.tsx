"use client";

// Both downloads side by side. The page is built with the files known at build time; the server's own latest*.json
// (written by each upload) replaces them when it answers.

import { useEffect, useState } from "react";
import downloads from "../../content/downloads.json";
import { DOWNLOADS } from "../../lib/site";
import { day, megabytes } from "../../lib/format";
import CopyButton from "../site/CopyButton";
import { visitorSystem, type System } from "./system";

type File = typeof downloads.mac;
type State = File | "missing";

function useLatest(name: string, known: File): State {
  const [file, setFile] = useState<State>(known);
  useEffect(() => {
    const controller = new AbortController();
    fetch(`/downloads/${name}`, { cache: "no-store", signal: controller.signal })
      .then(async (response) => {
        if (response.status === 404) return setFile("missing");
        const body = (await response.json()) as Partial<File>;
        if (typeof body.version === "string" && typeof body.sha256 === "string" && typeof body.size === "number") {
          setFile({ ...known, ...body });
        }
      })
      .catch(() => {});
    return () => controller.abort();
  }, [name, known]);
  return file;
}

type Panel = { system: "mac" | "windows"; title: string; needs: string; steps: string[]; check: string };

const PANELS: Panel[] = [
  {
    system: "mac",
    title: "Sid for Mac",
    needs: "Apple silicon, macOS 13 or later. Signed and notarized by Apple.",
    steps: ["Open SID-macos-arm64.dmg.", "Drag Sid onto Applications.", "Open Sid from Applications."],
    check: "shasum -a 256 ~/Downloads/SID-macos-arm64.dmg",
  },
  {
    system: "windows",
    title: "Sid for Windows",
    needs: "64-bit Windows 10 or later. A zip you unpack; no installer and no administrator.",
    steps: [
      "Unzip SID-windows-x86_64.zip into a folder of your own.",
      "Open the SID-windows folder and run SID.exe.",
      "Windows may warn that the app is not signed: More info, then Run anyway.",
    ],
    check: "Get-FileHash $HOME\\Downloads\\SID-windows-x86_64.zip",
  },
];

function Card({ panel, file, mine }: { panel: Panel; file: State; mine: boolean }) {
  return (
    <section className={mine ? "card mine" : "card"} id={panel.system} aria-labelledby={`${panel.system}-title`}>
      {mine && <p className="small">For your computer</p>}
      <h2 id={`${panel.system}-title`}>{panel.title}</h2>
      <p>{panel.needs}</p>
      {file === "missing" ? (
        <p>This download is not on the server right now. Try again later.</p>
      ) : (
        <>
          <p>
            Version {file.version}, {megabytes(file.size)}, {day(file.date)}
          </p>
          <p>
            <a className="btn btn-solid" href={DOWNLOADS[panel.system]} download>
              Download for {panel.system === "mac" ? "Mac" : "Windows"}
            </a>
          </p>
        </>
      )}
      <ol>
        {panel.steps.map((step) => (
          <li key={step}>{step}</li>
        ))}
      </ol>
      {file !== "missing" && (
        <details>
          <summary>Check the file (optional)</summary>
          <p>
            <code>{panel.check}</code>
          </p>
          <p>
            SHA-256: <code>{file.sha256}</code> <CopyButton value={file.sha256} />
          </p>
        </details>
      )}
    </section>
  );
}

export default function DownloadPanels() {
  const mac = useLatest("latest.json", downloads.mac);
  const windows = useLatest("latest-windows.json", downloads.windows);
  const [system, setSystem] = useState<System>("other");
  useEffect(() => setSystem(visitorSystem()), []);
  const panels = system === "windows" ? [...PANELS].reverse() : PANELS;

  return (
    <div className="cards">
      {panels.map((panel) => (
        <Card key={panel.system} panel={panel} file={panel.system === "mac" ? mac : windows} mine={panel.system === system} />
      ))}
    </div>
  );
}
