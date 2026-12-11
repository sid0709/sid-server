"use client";

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { vars } from "../../lib/css";
import { useReducedMotion } from "../../lib/motion";
import { openPalette } from "../../lib/palette-events";
import AgentPanel from "./AgentPanel";
import Typed, { type TypedState } from "./Typed";
import { useDemoScript, type Mode } from "./useDemoScript";

type Target = "flight" | "emp" | "dates" | "attach" | "clone" | "cost" | "submit" | "canvas";

/** Where the agent's cursor goes in each stage (see useDemoScript). Stages 0 and 1 leave it parked on the form. */
const TARGET_BY_STAGE: Partial<Record<number, Target>> = {
  2: "flight",
  3: "emp",
  4: "dates",
  5: "attach",
  6: "clone",
  7: "cost",
  8: "cost",
  9: "submit",
};

const typedState = (stage: number, at: number): TypedState => (stage < at ? "idle" : stage === at ? "typing" : "done");

function offsetIn(el: HTMLElement, root: HTMLElement) {
  let x = 0;
  let y = 0;
  let node: HTMLElement | null = el;
  while (node && node !== root) {
    x += node.offsetLeft;
    y += node.offsetTop;
    node = node.offsetParent as HTMLElement | null;
  }
  return { x, y };
}

function statusOf(mode: Mode, stage: number): { text: string; tone: "run" | "wait" | "done" | "stop" } {
  if (mode === "paused") return { text: "Paused · Waiting for you", tone: "wait" };
  if (mode === "manual") return { text: "Manual control · Your turn", tone: "wait" };
  if (mode === "stopped") return { text: "Stopped · Diary saved", tone: "stop" };
  if (stage === 7) return { text: "Paused · Needs you", tone: "wait" };
  if (stage === 9) return { text: "Submitted · Diary saved", tone: "done" };
  if (stage === 0) return { text: "Ready · Ask before acting", tone: "run" };
  return { text: "Running · You watch", tone: "run" };
}

type FieldProps = {
  label: string;
  text: string;
  state: TypedState;
  ask?: boolean;
  fieldRef: (el: HTMLElement | null) => void;
};

function Field({ label, text, state, ask, fieldRef }: FieldProps) {
  return (
    <div ref={fieldRef} className="field-mock" data-state={state} data-ask={ask ? "true" : undefined}>
      <span>{label}</span>
      <div className="field-value">
        {ask && state === "idle" ? <em>Asking you first...</em> : <Typed text={text} state={state} speed={38} />}
      </div>
    </div>
  );
}

export default function HeroDemo() {
  const reduced = useReducedMotion();
  const { stage, mode, pause, takeOver, stop, replay } = useDemoScript(reduced);
  const status = statusOf(mode, stage);

  const bodyRef = useRef<HTMLDivElement>(null);
  const targets = useRef<Partial<Record<Target, HTMLElement | null>>>({});
  const register = (key: Target) => (el: HTMLElement | null) => {
    targets.current[key] = el;
  };
  const [cursor, setCursor] = useState<{ x: number; y: number } | null>(null);

  const measure = useCallback(() => {
    const body = bodyRef.current;
    if (!body) return;
    const key = TARGET_BY_STAGE[stage];
    const el = targets.current[key ?? "canvas"];
    if (!el) return;
    const { x, y } = offsetIn(el, body);
    setCursor(
      key
        ? { x: x + Math.min(el.offsetWidth * 0.4, 140), y: y + el.offsetHeight * 0.55 }
        : { x: x + el.offsetWidth * 0.72, y: y + el.offsetHeight * 0.58 },
    );
  }, [stage]);

  useLayoutEffect(() => {
    measure();
  }, [measure]);

  // The cloned tab grows into place after the stage starts, so look again once it has settled.
  useEffect(() => {
    const settle = window.setTimeout(measure, 620);
    return () => window.clearTimeout(settle);
  }, [measure]);

  useEffect(() => {
    const body = bodyRef.current;
    if (!body) return;
    const observer = new ResizeObserver(measure);
    observer.observe(body);
    return () => observer.disconnect();
  }, [measure]);

  return (
    <div className="demo-wrap">
      <div className="browser-frame" role="region" aria-label="Interactive Sid desktop browser preview">
        <div className="browser-topbar">
          <div className="traffic-lights" aria-hidden="true">
            <span></span>
            <span></span>
            <span></span>
          </div>
          <div className="address-bar">
            <span className="address-url">
              <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" aria-hidden="true">
                <rect x="5" y="11" width="14" height="9" rx="2" />
                <path d="M8 11V8a4 4 0 0 1 8 0v3" />
              </svg>
              portal.example.org/travel-claim
            </span>
            <span className="address-pill">Work Profile</span>
          </div>
          <button type="button" className="topbar-kbd" onClick={openPalette} aria-label="Open the command palette">
            ⌘K
          </button>
        </div>

        <div className="browser-body" ref={bodyRef}>
          <aside className="tab-rail" aria-label="Vertical tab rail">
            <div className="rail-label">Pinned</div>
            <div className="tab-item">
              <span className="tab-dot"></span>
              <span>Mail &amp; Calendar</span>
            </div>
            <div className="rail-label">Work</div>
            <div className="tab-item active">
              <span className="tab-dot accent"></span>
              <span>Sid — Expense Claim</span>
            </div>
            <div className="tab-item tab-clone" data-on={stage >= 6} ref={register("clone")}>
              <span className="tab-dot accent"></span>
              <span>Sid (2) — Receipt Check</span>
              <span className="tab-badge">Clone</span>
            </div>
            <div className="tab-item" data-read={stage === 2} ref={register("flight")}>
              <span className="tab-dot"></span>
              <span>Flight Invoice PDF</span>
            </div>
            <div className="tab-item">
              <span className="tab-dot"></span>
              <span>Travel Policy</span>
            </div>
          </aside>

          <div className="browser-canvas" ref={register("canvas")}>
            <div className="canvas-card">
              <div className="canvas-header">
                <span>Travel Reimbursement Form</span>
                <span className="status-chip" data-tone={status.tone} aria-live="polite">
                  {status.text}
                </span>
              </div>
              <div className="form-grid-mock">
                <Field label="Employee ID" text="EMP-4092 (Vault)" state={typedState(stage, 3)} fieldRef={register("emp")} />
                <Field label="Trip Dates" text="May 12 – May 15" state={typedState(stage, 4)} fieldRef={register("dates")} />
                <Field label="Attachment" text="flight_receipt.pdf" state={typedState(stage, 5)} fieldRef={register("attach")} />
                <Field
                  label="Cost Center"
                  text="CC-2210 · Operations"
                  state={typedState(stage, 8)}
                  ask={stage === 7}
                  fieldRef={register("cost")}
                />
              </div>
              <div className="submit-row">
                <span className="success-chip" data-on={stage === 9}>
                  <svg width="13" height="13" viewBox="0 0 14 14" fill="none" aria-hidden="true">
                    <path d="M3 7.4 5.8 10 11 4.4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
                  </svg>
                  Claim submitted · Run diary saved
                </span>
                <span className="btn-submit" data-ready={stage >= 8} data-press={stage === 9} ref={register("submit")} aria-hidden="true">
                  Submit claim
                </span>
              </div>
            </div>

            <div className="canvas-card sources-card">
              <div className="sources-text">
                <strong>Sources checked (2 tabs)</strong>
                <span>Flight Invoice PDF · Memory Vault / Travel Policy</span>
              </div>
              <span className="secret-pill">key:corp_card</span>
            </div>
          </div>

          <AgentPanel stage={stage} mode={mode} onPause={pause} onTakeOver={takeOver} onStop={stop} onReplay={replay} />

          {cursor ? (
            <div
              className="agent-cursor"
              data-hidden={mode === "manual"}
              data-click={stage === 9}
              style={vars({ "--cx": `${cursor.x}px`, "--cy": `${cursor.y}px` })}
              aria-hidden="true"
            >
              <svg width="20" height="22" viewBox="0 0 20 22" fill="none">
                <path d="M2 1.5 17.2 10.4 9.9 12.1 6.4 19.2 2 1.5Z" fill="var(--accent)" stroke="#fff" strokeWidth="1.4" strokeLinejoin="round" />
              </svg>
              <span className="cursor-label">Sid</span>
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}
