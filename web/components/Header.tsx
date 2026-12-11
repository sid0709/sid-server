"use client";

import { useEffect, useState } from "react";
import { openPalette } from "../lib/palette-events";
import { toggleTheme, useTheme } from "../lib/theme";

const links = [
  ["#features", "Features"],
  ["#agent", "Agent"],
  ["#sync", "Sync"],
  ["#privacy", "Privacy"],
  ["#developers", "For developers"],
] as const;

export default function Header() {
  const theme = useTheme();
  const [menuOpen, setMenuOpen] = useState(false);
  const [current, setCurrent] = useState("");
  const [shortcut, setShortcut] = useState("⌘K");

  useEffect(() => {
    if (!/Mac|iPhone|iPad/.test(navigator.platform)) setShortcut("Ctrl K");
  }, []);

  // Mark the nav link of the section that is on screen.
  useEffect(() => {
    const sections = links
      .map(([href]) => document.querySelector<HTMLElement>(href))
      .filter((el): el is HTMLElement => el !== null);
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) if (entry.isIntersecting) setCurrent(`#${entry.target.id}`);
      },
      { rootMargin: "-45% 0px -50% 0px" },
    );
    sections.forEach((el) => observer.observe(el));
    return () => observer.disconnect();
  }, []);

  return (
    <header className="site-header">
      <div className="container nav-inner">
        <a className="brand" href="#" aria-label="Sid home">
          <span className="brand-mark" aria-hidden="true">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
              <rect x="4" y="4" width="11" height="11" rx="3" />
              <rect x="9" y="9" width="11" height="11" rx="3" />
            </svg>
          </span>
          <span>Sid</span>
        </a>

        <nav aria-label="Main navigation">
          <ul className="nav-links">
            {links.map(([href, label]) => (
              <li key={href}>
                <a href={href} aria-current={current === href ? "true" : undefined}>
                  {label}
                </a>
              </li>
            ))}
          </ul>
        </nav>

        <div className="nav-actions">
          <button className="palette-trigger" type="button" onClick={openPalette} aria-label="Open the command palette">
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" aria-hidden="true">
              <circle cx="11" cy="11" r="7" />
              <path d="m20 20-3.5-3.5" />
            </svg>
            <span className="palette-trigger-text">Search</span>
            <kbd>{shortcut}</kbd>
          </button>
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
          <a href="#download" className="btn btn-primary btn-sm nav-download">
            Download
          </a>
          <button
            className="mobile-toggle"
            type="button"
            aria-expanded={menuOpen}
            aria-controls="mobile-menu"
            aria-label={menuOpen ? "Close menu" : "Open menu"}
            onClick={() => setMenuOpen(!menuOpen)}
          >
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
              {menuOpen ? (
                <path d="M6 6l12 12M18 6 6 18" />
              ) : (
                <>
                  <line x1="3" y1="7" x2="21" y2="7" />
                  <line x1="3" y1="12" x2="21" y2="12" />
                  <line x1="3" y1="17" x2="21" y2="17" />
                </>
              )}
            </svg>
          </button>
        </div>
      </div>

      <div className="scroll-progress" aria-hidden="true"></div>

      <div id="mobile-menu" className={menuOpen ? "mobile-menu open" : "mobile-menu"}>
        <ul>
          {links.map(([href, label]) => (
            <li key={href}>
              <a href={href} onClick={() => setMenuOpen(false)}>
                {label}
              </a>
            </li>
          ))}
        </ul>
        <a href="#download" className="btn btn-primary" style={{ width: "100%" }} onClick={() => setMenuOpen(false)}>
          Download
        </a>
      </div>
    </header>
  );
}
