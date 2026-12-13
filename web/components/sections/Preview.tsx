"use client";

import { useState } from "react";
import { useTheme } from "../../lib/theme";
import FitToWidth from "../FitToWidth";
import MacWindow from "../preview/mac/MacWindow";
import PhoneBrowser from "../preview/phone/PhoneBrowser";

// "Try Sid here": Sid for Mac and Sid for iPhone as they are drawn by the apps, laid out at their real sizes and scaled
// to the screen, in the theme the page is in. Everything in them answers clicks; nothing loads from the network.

type Device = "mac" | "iphone";

export default function Preview() {
  const dark = useTheme() === "dark";
  const [device, setDevice] = useState<Device>("mac");

  return (
    <section id="preview" className="preview-section tight-top">
      <div className="container">
        <div className="section-head" data-reveal>
          <span className="eyebrow">LIVE PREVIEW</span>
          <h2>
            Try Sid <span className="grad">right here.</span>
          </h2>
          <p className="section-lead">
            The real Sid for Mac and iPhone, at the apps&apos; own sizes, colors and icons. Switch tabs, type an address,
            press Ask and let Sid read the page.
          </p>
        </div>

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

        <div className="preview-stage" data-device={device}>
          {device === "mac" ? (
            <FitToWidth width={1280} height={800}>
              <MacWindow dark={dark} />
            </FitToWidth>
          ) : (
            <div className="preview-phone">
              <FitToWidth width={426} height={898}>
                <PhoneBrowser dark={dark} />
              </FitToWidth>
            </div>
          )}
        </div>

        <p className="preview-note">
          A preview with sample pages: it opens no real sites, and Sid&apos;s answers here are written in advance. Light or
          dark follows this page&apos;s theme button.
        </p>
      </div>
    </section>
  );
}
