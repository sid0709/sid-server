"use client";

import { useEffect, useRef, useState } from "react";
import { chatReply, isOrder, missionFor, SUGGESTED } from "./agentScript";
import { Chat, type ChatLine, type Clip, Hero, type Mission, MissionCard, TopBar } from "./FullAgentParts";

// Sid's Full Agent (crates/agent-home, opened by the toolbar's Agent button: window/panes.rs `show_full_agent`). It takes
// the whole window: the top bar with the command bar, Sid in the portal with the chat under him, and the missions on the
// right (home/view.rs `wide_stage`; the day's plan on the left shows only in the app's demo). The same agent as the
// panel, in a bigger room. Orders become missions that run on the preview's sample pages and stop to ask before paying.

type Sid = { clip: Clip; main: string; sub: string };

const HELLO: Sid = { clip: "idle", main: "Hi, I'm Sid", sub: "" };

export default function MacFullAgent({ dark, onBrowser }: { dark: boolean; onBrowser: () => void }) {
  const [prefs, setPrefs] = useState({ humor: false, calm: false, dark });
  const [sid, setSid] = useState<Sid>({ ...HELLO, clip: "intro" });
  const [draft, setDraft] = useState("");
  const [lines, setLines] = useState<ChatLine[]>([]);
  const [typing, setTyping] = useState(false);
  const [missions, setMissions] = useState<Mission[]>([]);
  const input = useRef<HTMLInputElement>(null);
  const timers = useRef<ReturnType<typeof setTimeout>[]>([]);
  const nextId = useRef(0);
  /** The missions as last drawn, for timers that run after the state they were set from. */
  const shown = useRef<Mission[]>([]);

  useEffect(() => {
    shown.current = missions;
  }, [missions]);

  const later = (ms: number, run: () => void) => {
    timers.current.push(setTimeout(run, ms));
  };

  useEffect(() => {
    input.current?.focus({ preventScroll: true });
    const intro = setTimeout(() => setSid(HELLO), 3200);
    const pending = timers.current;
    return () => {
      clearTimeout(intro);
      pending.forEach(clearTimeout);
    };
  }, []);

  useEffect(() => setPrefs((now) => ({ ...now, dark })), [dark]);

  const update = (id: number, change: (mission: Mission) => Mission) =>
    setMissions((list) => list.map((mission) => (mission.id === id ? change(mission) : mission)));

  /** Walks a mission through its steps from `from`, then asks, or finishes. */
  const walk = (id: number, steps: Mission["steps"], from: number, asked: boolean) => {
    let at = 0;
    steps.forEach((step, index) => {
      if (index < from) return;
      at += step.ms;
      later(at, () => update(id, (mission) => ({ ...mission, step: Math.min(index + 1, steps.length - 1) })));
    });
    later(at + 300, () => {
      const mission = shown.current.find((item) => item.id === id);
      if (mission?.script.ask && !asked) {
        setSid({ clip: "think", main: "Asking", sub: " · a few details" });
        update(id, (item) => ({ ...item, status: "needs" }));
        return;
      }
      setSid({ clip: "done", main: "Done", sub: " · mission complete" });
      later(3600, () => setSid(HELLO));
      update(id, (item) => ({ ...item, status: "done", step: item.steps.length - 1 }));
    });
  };

  const send = (text: string) => {
    const said = text.trim();
    if (!said) return;
    setDraft("");
    setLines((list) => [...list, { from: "you", text: said }]);
    setTyping(true);
    setSid({ clip: "think", main: "Analyzing", sub: " · your message…" });
    if (!isOrder(said)) {
      later(900, () => {
        setTyping(false);
        setLines((list) => [...list, { from: "sid", text: chatReply(said) }]);
        setSid(HELLO);
      });
      return;
    }
    const script = missionFor(said);
    const id = ++nextId.current;
    later(1100, () => {
      setTyping(false);
      setLines((list) => [...list, { from: "sid", text: script.ack }]);
      setMissions((list) => [{ id, script, steps: script.steps, step: 0, status: "running" }, ...list]);
      setSid({ clip: "work", main: "Working", sub: " · on your mission" });
      walk(id, script.steps, 0, false);
    });
  };

  const answer = (mission: Mission, yes: boolean) => {
    const ask = mission.script.ask;
    if (!ask) return;
    if (!yes) {
      update(mission.id, (item) => ({ ...item, status: "stopped" }));
      setLines((list) => [...list, { from: "sid", text: "Okay — I stopped there. Nothing was booked or paid." }]);
      setSid(HELLO);
      return;
    }
    const steps = [...mission.steps, ...ask.after];
    update(mission.id, (item) => ({ ...item, steps, step: item.steps.length, status: "running" }));
    setSid({ clip: "work", main: "Working", sub: " · on your mission" });
    walk(mission.id, steps, mission.steps.length, true);
  };

  const running = missions.filter((mission) => mission.status === "running").length;
  const needs = missions.filter((mission) => mission.status === "needs").length;
  const done = missions.filter((mission) => mission.status === "done").length;
  const count = `${running} running${needs ? ` · ${needs} need you` : ""}${done ? ` · ${done} done` : ""}`;

  return (
    <div className="fa" data-light={!prefs.dark || undefined} data-calm={prefs.calm || undefined} role="group" aria-label="Sid's Full Agent">
      <div className="fa-neural" aria-hidden="true" />
      <div className="pm-lights fa-lights" aria-hidden="true">
        <i />
        <i />
        <i />
      </div>
      <TopBar
        draft={draft}
        onDraft={setDraft}
        onSubmit={() => send(draft)}
        input={input}
        prefs={prefs}
        onToggle={(name) => setPrefs((now) => ({ ...now, [name]: !now[name] }))}
        onBrowser={onBrowser}
        badge={draft.trim() ? (isOrder(draft) ? "order" : "chat") : null}
      />
      <div className="fa-stage">
        <div className="fa-main">
          <Hero clip={sid.clip} main={sid.main} sub={sid.sub} />
          <Chat lines={lines} typing={typing} suggestions={SUGGESTED} onSuggest={send} />
        </div>
        <div className="fa-missions">
          <div className="fa-missions-head">
            <strong>Missions</strong>
            <i style={{ flex: 1 }} />
            <span className="fa-missions-dot" data-live={running > 0 || undefined} />
            <span className="fa-count">{count}</span>
          </div>
          <div className="fa-lanes">
            {missions.length === 0 && <p className="fa-none">No missions yet.</p>}
            {missions.map((mission) => (
              <MissionCard key={mission.id} mission={mission} onAnswer={(yes) => answer(mission, yes)} />
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
