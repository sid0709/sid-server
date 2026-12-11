"use client";

import { collectionLabel, useSyncInfo } from "../../lib/useSyncInfo";

/** What the sync service at this address says about itself: whether it answers, and what it syncs. */
export default function SyncLive() {
  const info = useSyncInfo();
  const label =
    info.state === "online"
      ? "Sync service online"
      : info.state === "checking"
        ? "Checking the sync service"
        : "Sync service not reachable from here";

  return (
    <aside className="sync-live" data-spot data-reveal aria-label="Sync service status">
      <div className="live-head">
        <span className="live-state" data-state={info.state} aria-live="polite">
          <i aria-hidden="true"></i>
          {label}
        </span>
        <code>browser.acornapply.com</code>
      </div>
      <p>
        This address runs the Sid account and sync service. These are the kinds of data it syncs
        {info.state === "online" ? ", as the service reports them" : ""}:
      </p>
      <ul className="collections">
        {info.collections.map((name) => (
          <li key={name}>{collectionLabel(name)}</li>
        ))}
      </ul>
    </aside>
  );
}
