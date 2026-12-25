"use client";

import { useSyncInfo } from "../../lib/useSyncInfo";

// Whether the account service on this host answers, asked by the page itself.
export default function SyncStatus() {
  const info = useSyncInfo();
  return (
    <a className="footer-status" href="/healthz" rel="nofollow" data-state={info.state}>
      <i aria-hidden="true" />
      <span>{info.state === "online" ? "Sync service online" : info.state === "checking" ? "Checking sync service" : "Sync status"}</span>
    </a>
  );
}
