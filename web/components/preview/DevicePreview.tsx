"use client";

import { useState } from "react";
import { useTheme } from "../../lib/theme";
import FitToWidth from "../FitToWidth";
import MacWindow from "./mac/MacWindow";
import ThemedPhone from "./phone/ThemedPhone";

// The hero's window: Sid for Mac and Sid for iPhone as the apps draw them, laid out at their real sizes and scaled to
// the screen, in the theme the page is in. Everything in them answers clicks; nothing loads from the network.

type Device = "mac" | "iphone";

export default function DevicePreview() {
  const dark = useTheme() === "dark";
  const [device, setDevice] = useState<Device>("mac");

  return (
    <div id="preview" className="device-preview">
      <div className="preview-bar">
        <span className="preview-live">
          <i aria-hidden="true"></i>
          Live preview: click, type, press Ask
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
          <FitToWidth width={1280} height={800}>
            <MacWindow dark={dark} />
          </FitToWidth>
        ) : (
          <div className="preview-phone">
            <ThemedPhone />
          </div>
        )}
      </div>

      <p className="preview-note">
        Sample pages only: the preview opens no real sites, and Sid&apos;s answers in it are written in advance. Light or
        dark follows this page&apos;s theme button.
      </p>
    </div>
  );
}
