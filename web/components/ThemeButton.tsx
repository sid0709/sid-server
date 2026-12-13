"use client";

import { toggleTheme, useTheme } from "../lib/theme";

// The light and dark switch of the headers. The choice stays in this browser (lib/theme.ts).
export default function ThemeButton() {
  const theme = useTheme();

  return (
    <button className="icon-btn" type="button" aria-label="Toggle light and dark theme" onClick={toggleTheme}>
      {theme === "dark" ? (
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
          <circle cx="12" cy="12" r="4.5" />
          <path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
        </svg>
      ) : (
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
          <path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5Z" />
        </svg>
      )}
      <span className="icon-btn-text">{theme === "dark" ? "Light" : "Dark"}</span>
    </button>
  );
}
