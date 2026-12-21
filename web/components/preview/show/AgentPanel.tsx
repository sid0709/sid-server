"use client";

// The agent panel on the right of the show's window: what the agent sees, the person's request and the agent's answer,
// the mission card, and the composer the request is typed into. Only the panel's own list scrolls to keep the moving
// step or the waiting card in sight; the website around the show never scrolls.

import { useEffect, useRef } from "react";
import { Icon, SidAvatar } from "./icons";
import { MissionCard } from "./MissionCard";
import { MISSIONS } from "./missions";
import { activePage, PAGES, type ShowView } from "./view";

export function AgentPanel({ view, reduced }: { view: ShowView; reduced: boolean }) {
  const mission = MISSIONS[view.chapter];
  const page = PAGES[activePage(view)];
  const body = useRef<HTMLDivElement>(null);
  const progress = view.mission ? `${view.mission.state}:${view.mission.st.join(",")}` : view.asked ? "asked" : "";

  useEffect(() => {
    const box = body.current;
    if (!box) return;
    const focus = box.querySelector<HTMLElement>("[data-focus]");
    if (!progress) {
      box.scrollTop = 0;
      return;
    }
    const outer = box.getBoundingClientRect();
    const k = outer.height / box.clientHeight || 1;
    let top = box.scrollHeight;
    if (focus) {
      const r = focus.getBoundingClientRect();
      const offset = (r.top - outer.top) / k + box.scrollTop;
      const height = r.height / k;
      top =
        focus.dataset.focus === "card"
          ? Math.min(offset - 12, offset + height - box.clientHeight + 18)
          : offset - box.clientHeight * 0.4;
    }
    box.scrollTo({ top: Math.max(0, top), behavior: reduced ? "auto" : "smooth" });
  }, [progress, reduced]);

  const waiting = view.mission?.state === "waiting";
  return (
    <aside className="ss-agent" aria-label="Agent">
      <header className="ss-agenthead">
        <SidAvatar size={30} />
        <div>
          <b>Agent</b>
          <span>Sees {page.title}</span>
        </div>
        <Icon name="expand" size={15} />
        <Icon name="close" size={16} />
      </header>
      <div className="ss-agenttabs" aria-hidden="true">
        <span data-on>
          <Icon name="chat" size={14} /> Chat
        </span>
        <span>
          <Icon name="memory" size={14} /> Memory
        </span>
        <span>
          <Icon name="routine" size={14} /> Routines
        </span>
        <span>
          <Icon name="bell" size={14} /> Reminders
        </span>
      </div>
      <div className="ss-agentbody" ref={body}>
        {view.asked ? (
          <>
            <div className="ss-yourmsg">{mission.ask}</div>
            <div className="ss-sidmsg">
              <SidAvatar size={22} />
              <p>{mission.intro}</p>
            </div>
            <MissionCard view={view} />
          </>
        ) : (
          <div className="ss-agentempty">
            <SidAvatar size={44} />
            <b>What should I do?</b>
            <span>Ask about this tab, or give me a task with steps. I ask before I change your things.</span>
          </div>
        )}
      </div>
      <div className="ss-composer">
        <div className="ss-field" data-hot="composer" data-filled={view.draft ? true : undefined}>
          <span className="ss-draft">
            {view.draft || (waiting ? "Type an answer, or ask something else" : "Ask about this tab, or give a task")}
            {view.draft && <i className="ss-caret" />}
          </span>
          <span className="ss-send" data-hot="send" data-on={view.draft ? true : undefined}>
            <Icon name="send" size={15} stroke={2.4} />
          </span>
        </div>
        <small>Sees this tab · asks before changing your things</small>
      </div>
    </aside>
  );
}
