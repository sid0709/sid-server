"use client";

// The agent panel beside the page (desktop/src/sidebar): its header, the row of tools, the conversation with the run
// card and the permission card, and the composer with its line underneath. It stands the window's whole height.

import { useEffect, useRef } from "react";
import { AppIcon, SidMarkGlyph } from "./icons";
import { ERRANDS } from "./missions";
import { RunCard, clock, money, type RunActions } from "./RunCard";
import { PAGES, activePage, type ShowView } from "./view";

export type PanelActions = RunActions & { answer(allow: boolean): void };

function Line({ view }: { view: ShowView }) {
  const run = view.run;
  if (run?.stands === "leave") return <span className="sw-sub" data-waiting>Needs your input</span>;
  if (run?.stands === "taken") return <span className="sw-sub" data-waiting>You have the tab until you give it back</span>;
  if (run?.stands === "working")
    return <span className="sw-sub">{`Working · ${clock(run.seconds)} · ${money(run.cost)}`}</span>;
  const title = PAGES[activePage(view)];
  return <span className="sw-sub">{title.host ? `Sees ${title.title}` : "Sees this tab"}</span>;
}

const WAYS: [string, string, boolean][] = [
  ["star", "Find the best-reviewed option on this page and explain why.", false],
  ["compose", "Fill in this form with placeholder details and stop before submitting.", true],
  ["document", "Summarize the key facts on this page.", false],
  ["history", "Find a page you visited before: start with @history", false],
];

const WAY_ART: Record<string, string> = {
  star: "M12 3.6l2.6 5.3 5.8.8-4.2 4.1 1 5.8L12 16.9l-5.2 2.7 1-5.8-4.2-4.1 5.8-.8z",
  compose: "M12 4.5H6.5a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2V12M17.8 3.7a1.9 1.9 0 0 1 2.7 2.7L13 13.9l-3.4.8.8-3.4z",
  document: "M7 3.5h7l4 4V19a1.5 1.5 0 0 1-1.5 1.5h-9.5A1.5 1.5 0 0 1 5.5 19V5A1.5 1.5 0 0 1 7 3.5zM9 12h6M9 15.5h6",
  history: "M3.5 12a8.5 8.5 0 1 0 2.5-6M3.5 4v4.5H8M12 8v4.5l3 2",
};

function Empty() {
  return (
    <>
      <div className="sw-empty">
        <b>Ask about this tab, or hand me a task.</b>
        <span>Watch Sid work on the page and stop it anytime.</span>
      </div>
      <div className="sw-ways">
        {WAYS.map(([glyph, words, acts]) => (
          <div key={glyph} className="sw-way" data-acts={acts || undefined}>
            <i>
              <svg width={acts ? 14 : 16} height={acts ? 14 : 16} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                <path d={WAY_ART[glyph]} />
              </svg>
            </i>
            <span>{words}</span>
          </div>
        ))}
      </div>
    </>
  );
}

export function Panel({ view, actions }: { view: ShowView; actions: PanelActions }) {
  const flow = useRef<HTMLDivElement>(null);
  const run = view.run;
  const busy = run?.stands === "working" || run?.stands === "leave" || run?.stands === "taken";

  // The conversation follows what arrives, as the app's panel does.
  useEffect(() => {
    const el = flow.current;
    if (el) el.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
  }, [view.sent, view.permission, view.reply, run?.stands, run?.said, run?.open]);

  return (
    <aside className="sw-panel" aria-label="The agent panel">
      <header className="sw-head">
        <SidMarkGlyph size={28} />
        <div>
          <b>Agent</b>
          <Line view={view} />
        </div>
        <span className="sw-hbtn">
          <AppIcon name="more" size={16} />
        </span>
        <span className="sw-hbtn">
          <AppIcon name="expand" size={16} />
        </span>
        <span className="sw-hbtn">
          <AppIcon name="close" size={14} />
        </span>
      </header>
      <div className="sw-tools">
        <span data-on>
          <AppIcon name="chat" size={14} />
          Chat
          {run?.stands === "leave" && <em>1</em>}
        </span>
        <span>
          <AppIcon name="history" size={14} />
          History
        </span>
        <span>
          <AppIcon name="runs" size={14} />
          Runs
        </span>
      </div>
      <div className="sw-flow" ref={flow}>
        {!view.sent ? (
          <Empty />
        ) : (
          <>
            <div className="sw-bubble">{ERRANDS[view.errand].ask}</div>
            <RunCard view={view} actions={actions} />
            {view.permission && (
              <div className="sw-perm" role="group" aria-label="Permission">
                <div className="sw-permkind">
                  <i>
                    <AppIcon name="shield" size={14} />
                  </i>
                  Permission
                </div>
                <div className="sw-permq">{view.permission}</div>
                <div className="sw-pills">
                  <button type="button" data-hot="allow" data-main onClick={() => actions.answer(true)}>
                    Allow for this task
                  </button>
                  <button type="button" data-hot="deny" onClick={() => actions.answer(false)}>
                    Don’t allow
                  </button>
                </div>
              </div>
            )}
            {view.reply && (
              <div className="sw-reply">
                <SidMarkGlyph size={22} />
                <div>
                  <p>{view.reply}</p>
                  {view.errand === "form" && (
                    <div className="sw-sources">
                      <span>
                        <i>Q</i>quote_b.pdf, page 2
                      </span>
                      <span>
                        <i>M</i>mail.example
                      </span>
                    </div>
                  )}
                  <span className="sw-copy" aria-hidden="true">
                    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                      <rect x="8.5" y="8.5" width="11" height="11" rx="2.5" />
                      <path d="M15.5 8.5V6.5a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2" />
                    </svg>
                  </span>
                </div>
              </div>
            )}
          </>
        )}
      </div>
      <div className="sw-composer">
        <div className="sw-field" data-hot="composer" data-focus={view.typing || undefined}>
          <span className="sw-input">
            {view.draft ? (
              <>
                <span>{view.draft}</span>
                <i className="sw-caret" />
              </>
            ) : (
              <span className="sw-ph">
                {view.typing && <i className="sw-caret" />}
                <span>{busy ? "Tell Sid something while it works" : "Ask about this tab, or give a task"}</span>
              </span>
            )}
          </span>
          <span className="sw-send">
            {busy ? (
              <button type="button" className="sw-stop" aria-label="Stop Sid" onClick={actions.stop}>
                <i />
              </button>
            ) : (
              <span className="sw-sendbtn" data-ready={!!view.draft || undefined} data-hot="send">
                <AppIcon name="send" size={15} />
              </span>
            )}
          </span>
        </div>
        <div className="sw-line">
          <span className="sw-part">
            Ask first
            <AppIcon name="chevronSmall" size={12} />
          </span>
          <span className="sw-small">
            <AppIcon name="clip" size={14} />
          </span>
          <span className="sw-small">
            <AppIcon name="sliders" size={14} />
          </span>
          <span className="sw-small">
            <AppIcon name="cpu" size={14} />
          </span>
          <span className="sw-small">
            <AppIcon name="mic" size={14} />
          </span>
        </div>
      </div>
    </aside>
  );
}
