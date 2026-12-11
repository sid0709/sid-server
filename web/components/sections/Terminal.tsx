"use client";

import { Fragment, useEffect, useRef, useState } from "react";
import { useReducedMotion } from "../../lib/motion";

const lines = [
  { comment: "Start a clean Sid for one command", command: "sid launch -- npm test" },
  { comment: "Drive the Sid you use", command: "sid open example.com && sid read --json" },
  { comment: "Serve Sid's tools to MCP clients", command: "sid mcp" },
  { comment: "Chromium debugging port for Playwright (attach)", command: "sid launch --remote-debugging-port=9222" },
];

const offsets = lines.map((_, i) => lines.slice(0, i).reduce((sum, line) => sum + line.command.length, 0));
const TOTAL = lines.reduce((sum, line) => sum + line.command.length, 0);

/** Makes `sid <word>` stand out in a command. */
function Highlighted({ text }: { text: string }) {
  const parts = text.split(/(\bsid \w+)/g);
  return (
    <>
      {parts.map((part, i) =>
        /^sid \w+$/.test(part) ? (
          <span className="cmd-accent" key={i}>
            {part}
          </span>
        ) : (
          <Fragment key={i}>{part}</Fragment>
        ),
      )}
    </>
  );
}

export default function Terminal() {
  const reduced = useReducedMotion();
  const ref = useRef<HTMLDivElement>(null);
  const [typed, setTyped] = useState(TOTAL);
  const [copied, setCopied] = useState<number | null>(null);

  // The commands type themselves out when the terminal scrolls into view. Without JavaScript they are all there.
  useEffect(() => {
    const el = ref.current;
    if (!el || reduced) return;
    const box = el.getBoundingClientRect();
    let timer = 0;
    const type = () => {
      let count = 0;
      timer = window.setInterval(() => {
        count += 1;
        setTyped(count);
        if (count >= TOTAL) window.clearInterval(timer);
      }, 24);
    };
    setTyped(0);
    if (box.top < window.innerHeight * 0.8 && box.bottom > 0) {
      type();
      return () => window.clearInterval(timer);
    }
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (!entry.isIntersecting) return;
        observer.disconnect();
        type();
      },
      { threshold: 0.5 },
    );
    observer.observe(el);
    return () => {
      observer.disconnect();
      window.clearInterval(timer);
    };
  }, [reduced]);

  const copy = async (index: number) => {
    try {
      await navigator.clipboard.writeText(lines[index].command);
      setCopied(index);
      window.setTimeout(() => setCopied((c) => (c === index ? null : c)), 1600);
    } catch {
      // Clipboard access can be refused; the text stays selectable.
    }
  };

  return (
    <div className="terminal-card" ref={ref}>
      <div className="terminal-head">
        <span>sid CLI</span>
        <span>macOS · Linux · Windows</span>
      </div>
      <div className="terminal-body">
        {lines.map((line, index) => {
          const shown = Math.max(0, Math.min(line.command.length, typed - offsets[index]));
          const started = typed >= offsets[index];
          const typing = started && shown < line.command.length;
          return (
            <div className="term-block" key={line.command} data-started={started}>
              <div className="cmd-comment"># {line.comment}</div>
              <div className="term-line">
                <span className="term-prompt" aria-hidden="true">
                  $
                </span>
                <code>
                  <Highlighted text={line.command.slice(0, shown)} />
                  {typing ? <span className="caret" aria-hidden="true" /> : null}
                </code>
                <button type="button" className="copy-btn" onClick={() => copy(index)} aria-label={`Copy: ${line.command}`}>
                  {copied === index ? "Copied" : "Copy"}
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
