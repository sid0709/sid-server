import type { CSSProperties, ReactNode } from "react";

// An iPhone 17 Pro around the preview: its frame, the Dynamic Island, the status bar and the home indicator. `status`
// is the color of the status bar's text and glyphs, which iOS picks from what is behind them.

export default function PhoneFrame({ dark, status, children }: { dark: boolean; status?: string; children: ReactNode }) {
  return (
    <div className="pp" data-light={!dark || undefined} role="group" aria-label="Sid for iPhone, a live preview">
      <div className="pp-screen">
        {children}
        <div className="pp-status" style={status ? ({ "--status": status } as CSSProperties) : undefined} aria-hidden="true">
          <span>9:41</span>
          <span className="pp-status-icons">
            <svg width="19" height="12" viewBox="0 0 19 12" fill="currentColor">
              <rect x="0" y="8" width="3.2" height="4" rx="1" />
              <rect x="5" y="5.5" width="3.2" height="6.5" rx="1" />
              <rect x="10" y="3" width="3.2" height="9" rx="1" />
              <rect x="15" y="0" width="3.2" height="12" rx="1" />
            </svg>
            <svg width="17" height="12" viewBox="0 0 17 12" fill="currentColor">
              <path d="M8.5 2.6c2.4 0 4.6.9 6.2 2.5l1.3-1.3A10.4 10.4 0 0 0 8.5.8 10.4 10.4 0 0 0 1 3.8l1.3 1.3a8.6 8.6 0 0 1 6.2-2.5z" />
              <path d="M8.5 6.2c1.4 0 2.7.5 3.7 1.4l1.3-1.3a7.1 7.1 0 0 0-10 0l1.3 1.3a5.3 5.3 0 0 1 3.7-1.4z" />
              <path d="M8.5 9.6c.5 0 1 .2 1.3.5L8.5 11.5 7.2 10.1c.3-.3.8-.5 1.3-.5z" />
            </svg>
            <svg width="27" height="13" viewBox="0 0 27 13" fill="none">
              <rect x="0.5" y="0.5" width="23" height="12" rx="3.8" stroke="currentColor" strokeOpacity="0.4" />
              <rect x="2" y="2" width="20" height="9" rx="2.5" fill="currentColor" />
              <path d="M25 4.4v4.2c.8-.3 1.4-1.2 1.4-2.1s-.6-1.8-1.4-2.1z" fill="currentColor" fillOpacity="0.45" />
            </svg>
          </span>
        </div>
        <div className="pp-island" aria-hidden="true" />
        <div className="pp-home" aria-hidden="true" />
      </div>
    </div>
  );
}
