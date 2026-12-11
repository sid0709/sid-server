"use client";

import Typed, { type TypedState } from "./Typed";
import type { Mode } from "./useDemoScript";

type StepState = "pending" | "running" | "done" | "paused";

const REQUEST = "Fill this claim from my flight receipt tab and Memory Vault.";
const ANSWER = "CC-2210 · Operations";

function typedState(stage: number, at: number): TypedState {
  return stage < at ? "idle" : stage === at ? "typing" : "done";
}

function StepIcon({ state }: { state: StepState }) {
  if (state === "done") {
    return (
      <svg width="14" height="14" viewBox="0 0 14 14" fill="none" aria-hidden="true">
        <path d="M3 7.4 5.8 10 11 4.4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
      </svg>
    );
  }
  if (state === "paused") return <span aria-hidden="true">?</span>;
  return null;
}

type Props = {
  stage: number;
  mode: Mode;
  onPause: () => void;
  onTakeOver: () => void;
  onStop: () => void;
  onReplay: () => void;
};

export default function AgentPanel({ stage, mode, onPause, onTakeOver, onStop, onReplay }: Props) {
  const steps: { text: string; state: StepState }[] = [
    { text: "Read Flight Invoice PDF in tab 3", state: stage < 2 ? "pending" : stage === 2 ? "running" : "done" },
    { text: "Fill dates, ID, and attach receipt", state: stage < 3 ? "pending" : stage <= 5 ? "running" : "done" },
    { text: "Check the receipt in a cloned tab", state: stage < 6 ? "pending" : stage === 6 ? "running" : "done" },
    {
      text: stage >= 8 ? "Cost Center answered by you" : "Paused: need Cost Center before Submit",
      state: stage < 7 ? "pending" : stage === 7 ? "paused" : "done",
    },
    { text: "Submit the claim", state: stage < 9 ? "pending" : "done" },
  ];
  const finished = mode === "idle" || mode === "stopped";

  return (
    <aside className="agent-panel" aria-label="Sid agent panel">
      <div className="agent-panel-head">
        <span>Sid Agent</span>
        <span className="status-chip">Ask before acting</span>
      </div>

      <div className="agent-msg">
        <strong>You</strong>
        <span>
          &quot;
          <Typed text={REQUEST} state={typedState(stage, 1)} speed={34} />
          &quot;
        </span>
      </div>

      <ol className="agent-steps">
        {steps.map((step) => (
          <li className="agent-step" data-state={step.state} key={step.text}>
            <span className="step-mark">
              <StepIcon state={step.state} />
            </span>
            <span>{step.text}</span>
          </li>
        ))}
      </ol>

      <div className="question-card" data-open={stage === 7}>
        <div className="question-inner">
          <div className="question-card-title">Needs you · Cost Center</div>
          <div className="question-text">Which cost center should this trip go to?</div>
          <div className="answer-field" aria-hidden="true">
            <Typed text={ANSWER} state={typedState(stage, 7)} speed={46} delay={900} />
          </div>
        </div>
      </div>

      <div className="agent-controls">
        {finished ? (
          <button type="button" className="mini-btn accent" onClick={onReplay}>
            Replay the run
          </button>
        ) : (
          <>
            <button type="button" className="mini-btn" aria-pressed={mode === "paused"} onClick={onPause}>
              {mode === "paused" ? "Resume" : "Pause"}
            </button>
            <button type="button" className="mini-btn" aria-pressed={mode === "manual"} onClick={onTakeOver}>
              {mode === "manual" ? "Hand back" : "Take over"}
            </button>
            <button type="button" className="mini-btn accent" onClick={onStop}>
              Stop
            </button>
          </>
        )}
      </div>
    </aside>
  );
}
