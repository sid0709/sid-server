"use client";

import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import { OPEN_PALETTE } from "../lib/palette-events";
import { toggleTheme } from "../lib/theme";

type Item = {
  id: string;
  group: "Go to" | "Do";
  label: string;
  hint: string;
  keywords: string;
  run: () => void;
};

function go(hash: string) {
  return () => {
    window.location.hash = hash;
  };
}

function visit(path: string) {
  return () => {
    window.location.assign(path);
  };
}

const items: Item[] = [
  { id: "preview", group: "Go to", label: "Try Sid in this page", hint: "#preview", keywords: "demo preview mac iphone live try", run: go("#preview") },
  { id: "agent", group: "Go to", label: "Meet the agent", hint: "#agent", keywords: "cmd k ai tasks forms", run: go("#agent") },
  { id: "make", group: "Go to", label: "Make it yours", hint: "#make-it-yours", keywords: "vault memory skills mcp profiles", run: go("#make-it-yours") },
  { id: "sync", group: "Go to", label: "Sync between your devices", hint: "#sync", keywords: "iphone mac encrypted send tab account", run: go("#sync") },
  { id: "features", group: "Go to", label: "Browser essentials", hint: "#features", keywords: "tabs address bar reader extensions import", run: go("#features") },
  { id: "privacy", group: "Go to", label: "Privacy by default", hint: "#privacy", keywords: "trackers cookies dns telemetry", run: go("#privacy") },
  { id: "bench", group: "Go to", label: "Benchmarks", hint: "#benchmarks", keywords: "speed performance", run: go("#benchmarks") },
  { id: "mobile", group: "Go to", label: "iPhone & iPad", hint: "#mobile", keywords: "ios widgets handoff watch", run: go("#mobile") },
  { id: "dev", group: "Go to", label: "For developers & agents", hint: "#developers", keywords: "cli mcp playwright sid command", run: go("#developers") },
  { id: "download", group: "Go to", label: "Download Sid", hint: "#download", keywords: "install get", run: go("#download") },
  { id: "account", group: "Go to", label: "Sign in or create an account", hint: "/account/", keywords: "sign up register login sync devices delete", run: visit("/account/") },
  { id: "changelog", group: "Go to", label: "Changelog", hint: "/changelog/", keywords: "release notes updates new fixed version", run: visit("/changelog/") },
  { id: "policy", group: "Go to", label: "Privacy policy", hint: "/privacy/", keywords: "data account delete gdpr legal", run: visit("/privacy/") },
  { id: "terms", group: "Go to", label: "Terms of service", hint: "/terms/", keywords: "rules conditions legal", run: visit("/terms/") },
  { id: "theme", group: "Do", label: "Switch light / dark theme", hint: "theme", keywords: "appearance mode color", run: toggleTheme },
  {
    id: "health",
    group: "Do",
    label: "Open the sync service status",
    hint: "/healthz",
    keywords: "server health online",
    run: () => window.open("/healthz", "_blank", "noopener"),
  },
];

function rank(item: Item, query: string): number {
  const text = `${item.label} ${item.keywords}`.toLowerCase();
  const at = text.indexOf(query);
  if (at < 0) return -1;
  return item.label.toLowerCase().startsWith(query) ? 0 : at + 1;
}

export default function CommandPalette() {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const returnFocus = useRef<HTMLElement | null>(null);
  const listId = useId();

  const results = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items;
    return items
      .map((item) => ({ item, score: rank(item, q) }))
      .filter((entry) => entry.score >= 0)
      .sort((a, b) => a.score - b.score)
      .map((entry) => entry.item);
  }, [query]);

  const close = useCallback(() => {
    setOpen(false);
    setQuery("");
    setActive(0);
    returnFocus.current?.focus();
  }, []);

  const openIt = useCallback(() => {
    returnFocus.current = document.activeElement as HTMLElement | null;
    setOpen(true);
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        if (open) close();
        else openIt();
      }
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener(OPEN_PALETTE, openIt);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener(OPEN_PALETTE, openIt);
    };
  }, [open, close, openIt]);

  useEffect(() => {
    if (!open) return;
    inputRef.current?.focus();
    const previous = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    return () => {
      document.body.style.overflow = previous;
    };
  }, [open]);

  if (!open) return null;

  const choose = (item: Item | undefined) => {
    if (!item) return;
    close();
    // Let focus return first, then move: the hash jump should end on the section, not on the button.
    window.setTimeout(item.run, 0);
  };

  const onInputKey = (event: React.KeyboardEvent) => {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setActive((i) => (results.length ? (i + 1) % results.length : 0));
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActive((i) => (results.length ? (i - 1 + results.length) % results.length : 0));
    } else if (event.key === "Enter") {
      event.preventDefault();
      choose(results[active]);
    } else if (event.key === "Escape") {
      event.preventDefault();
      close();
    } else if (event.key === "Tab") {
      event.preventDefault();
    }
  };

  let lastGroup = "";

  return (
    <div className="palette-backdrop" onMouseDown={(e) => e.target === e.currentTarget && close()}>
      <div className="palette" role="dialog" aria-modal="true" aria-label="Command palette">
        <div className="palette-search">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
            <circle cx="11" cy="11" r="7" />
            <path d="m20 20-3.5-3.5" />
          </svg>
          <input
            id={`${listId}-input`}
            ref={inputRef}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setActive(0);
            }}
            onKeyDown={onInputKey}
            placeholder="Go to a section or run a command"
            role="combobox"
            aria-expanded="true"
            aria-controls={listId}
            aria-activedescendant={results[active] ? `${listId}-${results[active].id}` : undefined}
            aria-label="Search the page"
            autoComplete="off"
            spellCheck={false}
          />
          <kbd>esc</kbd>
        </div>

        <ul className="palette-list" id={listId} role="listbox" aria-label="Results">
          {results.length === 0 ? <li className="palette-empty">Nothing matches &ldquo;{query}&rdquo;.</li> : null}
          {results.map((item, index) => {
            const header = item.group !== lastGroup ? item.group : null;
            lastGroup = item.group;
            return (
              <li key={item.id} role="presentation">
                {header ? <div className="palette-group">{header}</div> : null}
                <div
                  id={`${listId}-${item.id}`}
                  role="option"
                  aria-selected={index === active}
                  className="palette-item"
                  data-active={index === active}
                  onMouseMove={() => setActive(index)}
                  onClick={() => choose(item)}
                >
                  <span>{item.label}</span>
                  <code>{item.hint}</code>
                </div>
              </li>
            );
          })}
        </ul>

        <div className="palette-foot" aria-hidden="true">
          <span>
            <kbd>↑</kbd> <kbd>↓</kbd> move
          </span>
          <span>
            <kbd>↵</kbd> open
          </span>
          <span>
            <kbd>esc</kbd> close
          </span>
        </div>
      </div>
    </div>
  );
}
