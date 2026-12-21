"use client";

import { useState } from "react";
import { useTheme } from "../../lib/theme";
import ThemedPhone from "./phone/ThemedPhone";
import MacAgentShow from "./show/MacAgentShow";

// The hero's window: on Mac, Sid's agent at work, played from the ad recordings (show/); on iPhone, Sid as the app draws
// it, which answers taps. Both are laid out at a fixed size and scaled to the screen, in the theme the page is in, and
// neither loads anything from another site.

type Device = "mac" | "iphone";

export default function DevicePreview() {
  const dark = useTheme() === "dark";
  const [device, setDevice] = useState<Device>("mac");

  return (
    <div id="preview" className="device-preview">
      <div className="preview-bar">
        <span className="preview-live">
          <i aria-hidden="true"></i>
          {device === "mac" ? "Watch the agent work" : "Live preview: tap, type, press Ask"}
        </span>
        <div className="preview-switch" role="tablist" aria-label="Device">
          {(["mac", "iphone"] as const).map((choice) => (
            <button
              key={choice}
              type="button"
              role="tab"
              aria-selected={device === choice}
              data-on={device === choice || undefined}
              onClick={() => setDevice(choice)}
            >
              {choice === "mac" ? "Mac" : "iPhone"}
            </button>
          ))}
        </div>
      </div>

      <div className="preview-stage" data-device={device}>
        {device === "mac" ? (
          <MacAgentShow dark={dark} />
        ) : (
          <div className="preview-phone">
            <ThemedPhone />
          </div>
        )}
      </div>

      <p className="preview-note">
        {device === "mac"
          ? "A recorded demo on made-up sites: Sid’s cursor and answers play as written, and nothing in it opens a real page. Light or dark follows this page’s theme button."
          : "Sample pages only: the preview opens no real sites, and Sid’s answers in it are written in advance. Light or dark follows this page’s theme button."}
      </p>
    </div>
  );
}
