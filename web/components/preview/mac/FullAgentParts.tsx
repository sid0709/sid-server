"use client";

import type { FormEvent, RefObject } from "react";
import { AgentIcon } from "../icons";
import type { MissionScript } from "./agentScript";

// The pieces of the Full Agent (crates/agent-home): the top bar (top_bar.rs, top_bar/command.rs), the hero with Sid in
// its portal (hero.rs), a mission's card (missions/lane.rs) and the chat (chat.rs, chat/message.rs). Sizes are the
// app's; MacFullAgent.tsx lays them out for a 1280 × 800 window.

export type Clip = "intro" | "idle" | "think" | "work" | "done";

export type Mission = {
  id: number;
  script: MissionScript;
  steps: MissionScript["steps"];
  step: number;
  status: "running" | "needs" | "done" | "stopped";
};

export type ChatLine = { from: "you" | "sid"; text: string };

type TopBarProps = {
  draft: string;
  onDraft: (text: string) => void;
  onSubmit: () => void;
  input: RefObject<HTMLInputElement | null>;
  prefs: { humor: boolean; calm: boolean; dark: boolean };
  onToggle: (name: "humor" | "calm" | "dark") => void;
  onBrowser: () => void;
  badge: "order" | "chat" | null;
};

export function TopBar({ draft, onDraft, onSubmit, input, prefs, onToggle, onBrowser, badge }: TopBarProps) {
  const submit = (event: FormEvent) => {
    event.preventDefault();
    onSubmit();
  };
  return (
    <div className="fa-top">
      <div className="fa-brand">
        <span className="fa-orb" aria-hidden="true" />
        <strong>Sid</strong>
        <button type="button" className="fa-browser" onClick={onBrowser}>
          <AgentIcon name="browser" size={14} color="var(--fa-acc)" />
          Browser
        </button>
      </div>
      <div className="fa-center">
        <form className="fa-command" onSubmit={submit}>
          <input
            ref={input}
            value={draft}
            onChange={(event) => onDraft(event.target.value)}
            placeholder="Ask Sid anything — or give him an order…"
            aria-label="Ask Sid anything, or give him an order"
          />
          {badge && <span className="fa-badge" data-order={badge === "order" || undefined}>{badge === "order" ? "Order → mission" : "Chat"}</span>}
          <button type="button" className="fa-mic" aria-label="Speak" onClick={() => input.current?.focus()}>
            <AgentIcon name="mic" size={17} color="var(--fa-ink2)" />
          </button>
          <button type="submit" className="fa-send" aria-label="Send">
            <AgentIcon name="sid" size={19} color="#ffffff" />
          </button>
        </form>
      </div>
      <div className="fa-tools">
        <div className="fa-toggles">
          {(
            [
              ["humor", "smile", "Humor"],
              ["calm", "calm", "Calm"],
              ["dark", "moon", "Dark"],
            ] as const
          ).map(([name, icon, label]) => (
            <button key={name} type="button" aria-pressed={prefs[name]} onClick={() => onToggle(name)}>
              <AgentIcon name={icon} size={14} />
              {label}
            </button>
          ))}
        </div>
        <span className="fa-avatar" aria-hidden="true">
          AK
        </span>
      </div>
    </div>
  );
}

/** The hero: the portal (214 pt, its centre 172 pt down), Sid's clip inside it, the state pill and the legend. */
export function Hero({ clip, main, sub }: { clip: Clip; main: string; sub: string }) {
  return (
    <div className="fa-hero" data-clip={clip}>
      <div className="fa-portal" aria-hidden="true">
        <i className="fa-glow" />
        <i className="fa-ring-solid" />
        <i className="fa-ring-dashed" />
        <i className="fa-disc" />
        <i className="fa-ring-arc" />
        {/* The clips are Sid's own (crates/agent-home/assets/clips), loaded only when the Full Agent opens. */}
        <img key={clip} className="fa-sid" src={`/preview/agent/${clip}.webp`} alt="" width={226} height={226} />
      </div>
      <div className="fa-state" role="status">
        <i data-active={clip === "think" || clip === "work" || undefined} data-done={clip === "done" || undefined} />
        {main}
        {sub && <span>{sub}</span>}
      </div>
      <div className="fa-legend" aria-hidden="true">
        <span>
          <i className="fa-legend-dot" />
          Memory
        </span>
        <span>
          <i className="fa-legend-box" />
          Skill, app or tool
        </span>
        <span>
          <i className="fa-legend-line" />
          Live link to a mission
        </span>
      </div>
    </div>
  );
}

export function MissionCard({ mission, onAnswer }: { mission: Mission; onAnswer: (yes: boolean) => void }) {
  const { script, steps, step, status } = mission;
  const current = steps[Math.min(step, steps.length - 1)];
  const progress = status === "done" ? 1 : Math.min(step + 1, steps.length) / steps.length;
  const pill = { running: "Running", needs: "Needs you", done: "Done", stopped: "Stopped" }[status];
  return (
    <div className="fa-lane" data-status={status}>
      <i className="fa-rail" aria-hidden="true" />
      <div className="fa-lane-head">
        <span className="fa-lane-icon">
          <AgentIcon name="browser" size={15} />
        </span>
        <div className="fa-lane-titles">
          <strong>{script.title}</strong>
          <span>Browser mission</span>
        </div>
        <span className="fa-pill" data-status={status}>
          {status === "running" && <i />}
          {pill}
        </span>
      </div>
      {status !== "done" && status !== "stopped" && (
        <>
          <div className="fa-step">
            <span>{status === "needs" && script.ask ? script.ask.text : current.text}</span>
            <em>
              {Math.min(step + 1, steps.length)}/{steps.length}
            </em>
          </div>
          <div className="fa-progress" aria-hidden="true">
            <i style={{ width: `${progress * 100}%` }} />
          </div>
        </>
      )}
      {status === "needs" && script.ask && (
        <div className="fa-ask">
          <button type="button" data-primary onClick={() => onAnswer(true)}>
            {script.ask.yes}
          </button>
          <button type="button" onClick={() => onAnswer(false)}>
            {script.ask.no}
          </button>
        </div>
      )}
      {status === "done" && (
        <div className="fa-result">
          <strong>Result</strong>
          {script.result}
        </div>
      )}
      {status === "stopped" && <div className="fa-step">Stopped before anything was paid.</div>}
    </div>
  );
}

export function Chat({ lines, typing, onSuggest, suggestions }: { lines: ChatLine[]; typing: boolean; onSuggest: (text: string) => void; suggestions: string[] }) {
  return (
    <div className="fa-chat">
      <div className="fa-chat-head">
        <strong>Sid</strong>
        <span>chat or give an order</span>
        <i style={{ flex: 1 }} />
        <span className="fa-chip">● Chat</span>
        <span className="fa-chip" data-accent>
          ● Order → mission
        </span>
      </div>
      <div className="fa-chat-list">
        {lines.length === 0 && (
          <div className="fa-try">
            {suggestions.map((text) => (
              <button key={text} type="button" onClick={() => onSuggest(text)}>
                {text}
              </button>
            ))}
          </div>
        )}
        {lines.map((line, index) => (
          <div key={index} className={line.from === "you" ? "fa-you" : "fa-sidmsg"}>
            {line.text}
          </div>
        ))}
        {typing && (
          <div className="fa-sidmsg fa-typing" aria-label="Sid is typing">
            <i />
            <i />
            <i />
          </div>
        )}
      </div>
    </div>
  );
}
