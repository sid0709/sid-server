"use client";

import { useRef } from "react";
import Link from "next/link";
import downloads from "../../content/downloads.json";
import { DOWNLOADS } from "../../lib/site";
import { SidMark } from "../SidMark";
import Icon from "./Icon";

export default function DownloadPicker({ onOpen }: { onOpen?: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  return <>
    <button className="btn btn-solid btn-sm" type="button" onClick={() => {onOpen?.();dialog.current?.showModal();}}>Download</button>
    <dialog className="landing-download-dialog" ref={dialog} aria-labelledby="downloadTitle" onClick={event => {
      const box = event.currentTarget.getBoundingClientRect();
      if (event.target === event.currentTarget && (event.clientX < box.left || event.clientX > box.right || event.clientY < box.top || event.clientY > box.bottom)) event.currentTarget.close();
    }}>
      <button className="xbtn" type="button" aria-label="Close download options" onClick={() => dialog.current?.close()}><Icon name="close"/></button>
      <SidMark width={54}/>
      <h2 id="downloadTitle">Download Sid</h2>
      <p>Choose the installer for your computer.</p>
      <a href={DOWNLOADS.mac} download><Icon name="apple"/><span><strong>Download for Mac</strong><small>Apple silicon · macOS 13+ · v{downloads.mac.version}</small></span></a>
      <a href={DOWNLOADS.windows} download><Icon name="win"/><span><strong>Download for Windows</strong><small>64-bit Windows · v{downloads.windows.version}</small></span></a>
      <Link href="/download/" className="lineLink" onClick={() => dialog.current?.close()}>View release details</Link>
    </dialog>
  </>;
}
