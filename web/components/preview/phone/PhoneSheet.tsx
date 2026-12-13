"use client";

import { useEffect, useRef, useState } from "react";
import { goalOf, hostOf, phoneSummary, scriptFor, type PageKind } from "../demo";
import { PhoneIcon, SidMark } from "../icons";
import { useTypedLines } from "../useDemoBrowser";
import SiteFav from "./SiteFav";

// Sid's sheet on iPhone (Sid/SidChatSheet.swift): half the screen high, with where the question is about, the chat, the
// quick actions and the field. On iPhone Sid answers on the device; here its answers are the preview's written ones.

type Message = { from: "you" | "sid"; lines: string[] };

type Props = { kind: PageKind; address: string; title: string; onClose: () => void };

export default function PhoneSheet({ kind, address, title, onClose }: Props) {
  const [messages, setMessages] = useState<Message[]>([]);
  const [draft, setDraft] = useState("");
  const [answer, setAnswer] = useState<string[] | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const talk = useRef<HTMLDivElement>(null);
  const onPage = kind !== "start";
  const typed = useTypedLines(answer, () => {
    setMessages((list) => [...list, { from: "sid", lines: answer ?? [] }]);
    setAnswer(null);
  });

  useEffect(() => () => clearTimeout(timer.current), []);
  useEffect(() => {
    talk.current?.scrollTo({ top: talk.current.scrollHeight });
  }, [messages, typed]);

  const ask = (question: string, summary = false) => {
    if (!question.trim() || answer) return;
    setMessages((list) => [...list, { from: "you", lines: [question.trim()] }]);
    setDraft("");
    let lines: string[];
    if (summary) {
      const points = phoneSummary(kind);
      lines = points.length ? [`Here is “${title}” in short.`, ...points] : ["There isn't much text here to summarize."];
    } else {
      const reply = scriptFor(goalOf(question), kind, question).reply;
      lines = reply.map((line) => line.replace(/^• /, ""));
    }
    timer.current = setTimeout(() => setAnswer(lines), 500);
  };

  const showing = answer ? [...messages, { from: "sid" as const, lines: typed }] : messages;

  return (
    <>
      <div className="pp-scrim" onClick={onClose} aria-hidden="true" />
      <div className="pp-sheet" role="dialog" aria-label="Sid">
        <span className="pp-grabber" aria-hidden="true" />
        <div className="pp-sheet-head">
          <span className="pp-scope">
            {onPage ? <SiteFav host={hostOf(address)} size={22} radius={7} fontSize={11} /> : <SidMark width={14} color="var(--brand)" />}
            {onPage ? "This page" : "New tab"}
          </span>
          <span style={{ flex: 1 }} />
          <button type="button" className="pp-round38" aria-label="Close Sid" onClick={onClose}>
            <PhoneIcon name="x" size={18} />
          </button>
        </div>
        <div className="pp-talk" ref={talk}>
          {showing.length === 0 ? (
            <div className="pp-talk-empty">
              <SidMark width={26} color="var(--brand)" style={{ marginBottom: 6 }} />
              <strong>{onPage ? "What shall we do with this page?" : "Ask Sid anything"}</strong>
              <span>Ask a question, or pick a quick action below.</span>
            </div>
          ) : (
            showing.map((message, index) =>
              message.from === "you" ? (
                <div key={index} className="pp-ask">
                  {message.lines[0]}
                </div>
              ) : (
                <div key={index} className="pp-answer">
                  <SidMark width={15} color="var(--brand)" />
                  {message.lines.map((line, at) =>
                    line || at === 0 ? (
                      <p key={at}>
                        {at > 0 && <span style={{ color: "var(--muted)" }}>•</span>}
                        <span>{line}</span>
                      </p>
                    ) : null,
                  )}
                </div>
              ),
            )
          )}
        </div>
        {onPage && (
          <div className="pp-chips">
            <button type="button" className="pp-chip" data-primary onClick={() => ask("Summarize this page in 3 lines", true)}>
              <SidMark width={12} color="var(--accent)" />
              3-line summary
            </button>
            <button type="button" className="pp-chip">
              <PhoneIcon name="lasso" size={16} color="var(--muted)" />
              Pick an area
            </button>
          </div>
        )}
        <form
          className="pp-composer"
          onSubmit={(event) => {
            event.preventDefault();
            ask(draft);
          }}
        >
          <span style={{ width: 44, height: 44, display: "flex", alignItems: "center", justifyContent: "center" }} aria-hidden="true">
            <PhoneIcon name="plus" size={21} color="var(--muted)" />
          </span>
          <input value={draft} onChange={(event) => setDraft(event.target.value)} placeholder={onPage ? "Ask about this page…" : "Ask anything…"} aria-label="Ask Sid" />
          <button type="submit" className="pp-send" aria-label="Send" disabled={!draft.trim()}>
            <PhoneIcon name="send" size={21} color="var(--on-accent)" />
          </button>
        </form>
      </div>
    </>
  );
}
