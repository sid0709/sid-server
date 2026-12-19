"use client";

import { useSyncInfo } from "../../lib/useSyncInfo";

export default function Footer() {
  const info = useSyncInfo();

  return (
    <footer>
      <div className="container footer-inner">
        <span className="footer-brand">Sid Browser</span>
        <span>No analytics. No remote collection.</span>
        <nav className="footer-links" aria-label="Account, policies and contact">
          <a href="/changelog/">Changelog</a>
          <a href="/account/">Account</a>
          <a href="/privacy/">Privacy</a>
          <a href="/terms/">Terms</a>
          <a href="mailto:sid@helpmesid.com">Contact</a>
        </nav>
        <a className="footer-status" href="/healthz" data-state={info.state}>
          <i aria-hidden="true"></i>
          {info.state === "online" ? "Sync service online" : info.state === "checking" ? "Checking sync service" : "Sync status"}
        </a>
      </div>
    </footer>
  );
}
