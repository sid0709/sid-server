"use client";

import { useId, useMemo, useState } from "react";

type Kind = "tab" | "history" | "bookmark";

const entries: { kind: Kind; title: string; url: string }[] = [
  { kind: "tab", title: "Architecture Spec (Work)", url: "docs.example.com/design/architecture" },
  { kind: "tab", title: "Payments design spec", url: "docs.example.com/payments" },
  { kind: "tab", title: "Flight Invoice PDF", url: "mail.example.com/invoice" },
  { kind: "history", title: "Design systems at scale", url: "blog.example.com/design-systems" },
  { kind: "history", title: "Spec template for design reviews", url: "wiki.example.com/spec-template" },
  { kind: "bookmark", title: "Design tokens spec", url: "tokens.example.org/spec" },
  { kind: "bookmark", title: "Release checklist", url: "wiki.example.com/release" },
];

const scopes: Record<string, Kind> = { "@tabs": "tab", "@history": "history", "@bookmarks": "bookmark" };
const kindLabel: Record<Kind, string> = { tab: "Tab", history: "History", bookmark: "Bookmark" };

export default function OmniboxDemo() {
  const inputId = useId();
  const [value, setValue] = useState("@tabs design spec");

  const results = useMemo(() => {
    const [first = "", ...rest] = value.trim().split(/\s+/);
    const scope = scopes[first.toLowerCase()];
    const words = (scope ? rest : [first, ...rest]).filter(Boolean).map((w) => w.toLowerCase());
    return entries
      .filter((entry) => (scope ? entry.kind === scope : true))
      .filter((entry) => words.every((word) => `${entry.title} ${entry.url}`.toLowerCase().includes(word)))
      .slice(0, 4);
  }, [value]);

  return (
    <div className="vignette omnibox">
      <label className="sr-only" htmlFor={inputId}>
        Try the address bar
      </label>
      <div className="omnibox-field">
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" aria-hidden="true">
          <circle cx="11" cy="11" r="7" />
          <path d="m20 20-3.5-3.5" />
        </svg>
        <input
          id={inputId}
          value={value}
          onChange={(e) => setValue(e.target.value)}
          spellCheck={false}
          autoComplete="off"
          placeholder="Try @tabs, @history or @bookmarks"
        />
      </div>
      <ul className="omnibox-results" aria-live="polite">
        {results.length === 0 ? <li className="omnibox-empty">No match. Try fewer words.</li> : null}
        {results.map((entry, index) => (
          <li key={entry.url} data-first={index === 0}>
            <span className="omnibox-kind" data-kind={entry.kind}>
              {kindLabel[entry.kind]}
            </span>
            <span className="omnibox-title">{entry.title}</span>
            <span className="omnibox-hint">{entry.kind === "tab" ? "Switch to tab →" : entry.url}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}
