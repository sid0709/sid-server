"use client";

import { useEffect, useState } from "react";
import { openPalette } from "../lib/palette-events";
import Brand from "./Brand";
import ThemeButton from "./ThemeButton";

const links = [
  ["#preview", "Try it"],
  ["#features", "Features"],
  ["#agent", "Agent"],
  ["#sync", "Sync"],
  ["#privacy", "Privacy"],
  ["#developers", "For developers"],
  ["#whats-new", "What's new"],
] as const;

export default function Header() {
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
        <Brand href="#" />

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
          <ThemeButton />
          <a href="/account/" className="btn btn-secondary btn-sm nav-account">
            Sign in
          </a>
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
        <a href="/account/" className="btn btn-secondary" style={{ width: "100%" }}>
          Sign in or create an account
        </a>
        <a href="#download" className="btn btn-primary" style={{ width: "100%" }} onClick={() => setMenuOpen(false)}>
          Download
        </a>
      </div>
    </header>
  );
}
