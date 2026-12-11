"use client";

import { useState } from "react";

export default function ControlBanner() {
  const [connected, setConnected] = useState(true);

  return (
    <div className="control-banner-mock" data-connected={connected} role="status" aria-live="polite">
      <span className="banner-text">
        <i className="banner-dot" aria-hidden="true"></i>
        {connected ? (
          <span>
            <strong>Claude is using Sid</strong> · Connected via MCP
          </span>
        ) : (
          <span>
            <strong>Session stopped</strong> · External access revoked
          </span>
        )}
      </span>
      <button className="stop-pill" type="button" onClick={() => setConnected(!connected)}>
        {connected ? "Stop" : "Reconnect"}
      </button>
    </div>
  );
}
