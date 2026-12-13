"use client";

import { useEffect, useRef, useState } from "react";
import { goalOf, hostOf, HISTORY_SUGGESTION, MAC_SUGGESTIONS, scriptFor, TRIP_FIELDS, type PageKind } from "../demo";
import { MacIcon, SidMark } from "../icons";
import { useTypedLines } from "../useDemoBrowser";
import SiteIcon from "./SiteIcon";

// The agent panel (sidebar.rs, sidebar/view.rs, sidebar/composer.rs): its header, the History and Runs tools, the chat
// and the composer. Sid's answers here are written out in demo.ts: the website runs no model.

type Entry =
  | { kind: "user"; text: string }
  | { kind: "activity"; text: string }
  | { kind: "reply"; lines: string[] }
  | { kind: "took"; seconds: number };

type Props = {
  width: number;
  shown: number;
  address: string;
  page: PageKind;
  dark: boolean;
  /** A question asked from elsewhere (the address list, the start page), with a new id each time. */
  asked: { id: number; text: string } | null;
  onFill: (fields: number) => void;
  onClose: () => void;
};

const IDLE = "Ask Sid to do something on this page";
const BUSY = "Tell Sid something while it works";

export default function MacSidebar({ width, shown, address, page, dark, asked, onFill, onClose }: Props) {
  const [entries, setEntries] = useState<Entry[]>([]);
  const [text, setText] = useState("");
  const [running, setRunning] = useState(false);
  const [reply, setReply] = useState<string[] | null>(null);
  const started = useRef(0);
  const timers = useRef<ReturnType<typeof setTimeout>[]>([]);
  const flow = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const typed = useTypedLines(reply, () => {
    setEntries((list) => [...list, { kind: "reply", lines: reply ?? [] }, { kind: "took", seconds: Math.max(2, Math.round((Date.now() - started.current) / 1000)) }]);
    setReply(null);
    setRunning(false);
  });

  useEffect(() => () => timers.current.forEach(clearTimeout), []);
  useEffect(() => {
    flow.current?.scrollTo({ top: flow.current.scrollHeight });
  }, [entries, typed]);

  const later = (ms: number, run: () => void) => timers.current.push(setTimeout(run, ms));

  const send = (question: string) => {
    const words = question.trim();
    if (!words || running) return;
    const script = scriptFor(goalOf(words), page, words);
    started.current = Date.now();
    setRunning(true);
    setText("");
    setEntries((list) => [...list, { kind: "user", text: words }]);
    let at = 450;
    script.steps.forEach((step) => {
      later(at, () => setEntries((list) => [...list, { kind: "activity", text: step }]));
      at += 900;
    });
    if (script.fills) {
      TRIP_FIELDS.forEach((_, index) => later(at - 700 + index * 380, () => onFill(index + 1)));
      at += TRIP_FIELDS.length * 380;
    }
    later(at, () => setReply(script.reply));
  };

  const pending = useRef(0);
  useEffect(() => {
    if (asked && asked.id !== pending.current) {
      pending.current = asked.id;
      send(asked.text);
    }
  });

  const site = hostOf(address);
  const fresh = entries.length === 0 && !running;
  const canSend = text.trim().length > 0;

  return (
    <div className="pm-sidebar" style={{ width: width * shown }} inert={shown === 0}>
      <div className="pm-sidebar-frame" style={{ width }}>
        <div className="pm-panel">
          <div className="pm-panel-head">
            <SidMark width={16} color="#3d6cf5" />
            <strong>Sid</strong>
            {running && <span className="pm-working">Working</span>}
            <span style={{ flex: 1 }} />
            <button type="button" className="pm-glyph" aria-label="Download the agent's logs">
              <MacIcon name="download-circle" size={15} color="var(--p-muted)" />
            </button>
            {!running && (
              <>
                <button type="button" className="pm-glyph" aria-label="Chat history">
                  <MacIcon name="history" size={15} color="var(--p-muted)" />
                </button>
                <button type="button" className="pm-glyph" aria-label="New chat" onClick={() => (setEntries([]), input.current?.focus())}>
                  <MacIcon name="compose" size={15} color="var(--p-muted)" />
                </button>
              </>
            )}
            <button type="button" className="pm-glyph" aria-label="Hide Sid" onClick={onClose}>
              <MacIcon name="close" size={15} color="var(--p-muted)" />
            </button>
          </div>
          <div className="pm-tools">
            <button type="button">History</button>
            <button type="button">Runs</button>
          </div>

          <div className="pm-flow" ref={flow}>
            {fresh ? (
              <div className="pm-empty">
                <h3>What should I do in this tab?</h3>
                <p>Watch Sid work on the page and stop it anytime.</p>
                {MAC_SUGGESTIONS.map((suggestion) => (
                  <button key={suggestion.goal} type="button" className="pm-card" onClick={() => (setText(suggestion.text), input.current?.focus())}>
                    <MacIcon name={suggestion.icon} size={16} color="#3d6cf5" />
                    {suggestion.text}
                  </button>
                ))}
                <button type="button" className="pm-card" onClick={() => (setText("@history "), input.current?.focus())}>
                  <MacIcon name="history" size={16} color="#3d6cf5" />
                  {HISTORY_SUGGESTION}
                </button>
              </div>
            ) : (
              <div className="pm-chat">
                {entries.map((entry, index) => {
                  if (entry.kind === "user") return <div key={index} className="pm-bubble">{entry.text}</div>;
                  if (entry.kind === "activity")
                    return (
                      <div key={index} className="pm-activity">
                        <i />
                        <span>{entry.text}</span>
                      </div>
                    );
                  if (entry.kind === "reply")
                    return (
                      <div key={index} className="pm-reply">
                        {entry.lines.map((line, at) => (
                          <p key={at}>{line}</p>
                        ))}
                      </div>
                    );
                  return (
                    <div key={index} className="pm-took">
                      <MacIcon name="timer" size={13} color="var(--p-muted)" />
                      Took {entry.seconds} seconds
                    </div>
                  );
                })}
                {reply && (
                  <div className="pm-reply">
                    {typed.map((line, at) => (line ? <p key={at}>{line}</p> : null))}
                  </div>
                )}
              </div>
            )}
          </div>

          <form
            className="pm-composer-wrap"
            onSubmit={(event) => {
              event.preventDefault();
              send(text);
            }}
          >
            <div className="pm-composer">
              {site && (
                <span className="pm-tab-chip" data-working={running || undefined}>
                  <SiteIcon address={address} size={14} dark={dark} />
                  {running ? `Working in ${site}` : site}
                </span>
              )}
              <input
                ref={input}
                className="pm-composer-field"
                value={text}
                onChange={(event) => setText(event.target.value)}
                placeholder={running ? BUSY : IDLE}
                aria-label="Ask Sid"
              />
              <div className="pm-controls">
                <span className="pm-options" title="How I see the page">
                  <MacIcon name="sliders" size={15} color="var(--p-muted)" />
                </span>
                <span className="pm-model">claude-sonnet-5.5</span>
                <span style={{ flex: 1 }} />
                <span className="pm-autonomy">Ask first</span>
                <button type="submit" className="pm-send" data-ready={canSend || undefined} aria-label="Send" disabled={!canSend}>
                  <MacIcon name="send" size={15} color={canSend ? "#ffffff" : "var(--p-tertiary)"} />
                </button>
              </div>
            </div>
          </form>
        </div>
      </div>
    </div>
  );
}
