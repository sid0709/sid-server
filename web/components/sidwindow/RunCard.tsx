// The card of a run in the agent panel (agent-home/src/run_card*): how it stands, the plan as a bar of stages, a
// row for each step, what it has come to in time and cost, and Take over, Stop and Watch.

import { AppIcon, FavBadge } from "./icons";
import { ERRANDS } from "./missions";
import { PAGES, activePage, type ShowView, type Stands, type StepState } from "./view";

export type RunActions = { takeOver(): void; giveBack(): void; stop(): void; toggleSteps(): void };

const STATUS: Record<Stands, string> = {
  working: "Working",
  leave: "Needs your permission",
  taken: "You have the tab",
  done: "Done",
  stopped: "Stopped",
};

export const clock = (seconds: number) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
export const money = (cost: number) => `$${cost >= 0.01 ? cost.toFixed(2) : cost.toFixed(3)}`;

type Mark = "done" | "now" | "waiting" | "held" | "todo" | "stopped";

function markOf(step: StepState, stands: Stands): Mark {
  if (step === "done") return "done";
  if (step === "todo") return "todo";
  return stands === "leave" ? "waiting" : stands === "taken" ? "held" : stands === "stopped" ? "stopped" : "now";
}

function StepMark({ mark }: { mark: Mark }) {
  return (
    <span className="sw-mk" data-mark={mark}>
      <i>{mark === "done" ? <AppIcon name="check" size={11} /> : mark === "waiting" ? "?" : mark === "stopped" ? "–" : null}</i>
    </span>
  );
}

export function RunCard({ view, actions }: { view: ShowView; actions: RunActions }) {
  const run = view.run;
  if (!run) return null;
  const errand = ERRANDS[view.errand];
  const { stands } = run;
  const live = stands === "working" || stands === "leave" || stands === "taken";
  const done = run.steps.filter((s) => s === "done").length;
  const label = stands === "working" ? `Working · step ${Math.min(done + 1, run.steps.length)} of ${run.steps.length}` : STATUS[stands];
  const page = PAGES[activePage(view)];
  const shown = live || run.open;
  return (
    <div className="sw-run" data-stands={stands}>
      <div className="sw-runhead">
        <span className="sw-dot" data-stands={stands} />
        <span className="sw-runtitle">{errand.ask}</span>
        <span className="sw-status" data-stands={stands}>
          {label}
        </span>
      </div>
      <div className="sw-bar">
        {run.steps.map((step, i) => (
          <i key={i} data-mark={markOf(step, stands)} />
        ))}
      </div>
      {shown && (
        <div className="sw-steps">
          {run.steps.map((step, i) => {
            const mark = markOf(step, stands);
            const current = live && step === "now";
            return (
              <div key={i} className="sw-step" data-mark={mark}>
                <StepMark mark={mark} />
                <div>
                  <span className="sw-stepwords">{errand.steps[i]}</span>
                  {current && run.said && <span className="sw-said">{run.said}</span>}
                  {current && run.now && <span className="sw-now">{run.now}</span>}
                  {current && page.host && page.fav && (
                    <span className="sw-site">
                      <FavBadge fav={page.fav} size={15} />
                      <span>{page.host}</span>
                    </span>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
      <div className="sw-folds">
        {live ? (
          <span className="sw-fold">
            Show the record
            <AppIcon name="chev" size={12} />
          </span>
        ) : (
          <button type="button" className="sw-fold" aria-expanded={run.open} onClick={actions.toggleSteps} data-hot="fold">
            <span>{run.open ? "Hide the steps" : `Show all ${run.steps.length} steps`}</span>
            <span data-up={run.open || undefined}>
              <AppIcon name="chev" size={12} />
            </span>
          </button>
        )}
      </div>
      {live ? (
        <div key="live" className="sw-live">
          <span>
            <AppIcon name="timer" size={13} />
            <span>{clock(run.seconds)}</span>
          </span>
          ·<b>{money(run.cost)}</b>
        </div>
      ) : (
        <div key="took" className="sw-took">
          <AppIcon name="timer" size={13} />
          {stands === "stopped" ? "Stopped after" : "Took"} {run.seconds >= 60 ? `${Math.floor(run.seconds / 60)}m ${run.seconds % 60}s` : `${run.seconds}s`} ·
          <b>{money(run.cost)}</b>
        </div>
      )}
      {live && (
        <div className="sw-acts">
          {stands === "taken" ? (
            <button type="button" className="sw-actbtn" data-main onClick={actions.giveBack}>
              Give back to Sid
            </button>
          ) : (
            <button type="button" className="sw-actbtn" onClick={actions.takeOver}>
              Take over
            </button>
          )}
          <button type="button" className="sw-actbtn" onClick={actions.stop}>
            Stop
          </button>
          {stands === "working" && <span className="sw-actbtn">Watch in Full Agent</span>}
        </div>
      )}
    </div>
  );
}
