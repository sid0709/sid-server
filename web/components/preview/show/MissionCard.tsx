// The mission as the agent panel shows it while it runs: a bar of steps, the list with a line under each step that has
// started, the card a step stops on for the person's OK, and the summary once it is done.

import { Fragment } from "react";
import { FavBadge, Icon } from "./icons";
import { MISSIONS, photo, type Card } from "./missions";
import type { ShowView, StepState } from "./view";

function StepIcon({ state }: { state: StepState }) {
  if (state === "done")
    return (
      <span className="ss-sicon" data-s="done">
        <Icon name="check" size={11} stroke={3} />
      </span>
    );
  if (state === "wait") return <span className="ss-sicon" data-s="wait">?</span>;
  return <span className="ss-sicon" data-s={state} />;
}

function ApprovalCard({ card, index, total }: { card: Card; index: number; total: number }) {
  return (
    <div className="ss-card" data-focus="card">
      <div className="ss-cardkick">
        <span className="ss-cardicon">
          <Icon name={card.kicker === "Your turn" ? "user" : "check"} size={12} stroke={2.6} />
        </span>
        {card.kicker}
        <em>
          Step {index + 1} of {total}
        </em>
      </div>
      <b className="ss-cardq">{card.q}</b>
      <p className="ss-cardwhy">{card.why}</p>
      {card.changes?.map((change) => (
        <div key={change.where} className="ss-change">
          <div className="ss-changehead">
            <span className="ss-tick">
              <Icon name="check" size={10} stroke={3.4} />
            </span>
            <FavBadge fav={change.fav} size={15} />
            <span>{change.where}</span>
            <em>{change.badge}</em>
          </div>
          <ul>
            {change.lines.map((line) => (
              <li key={line}>{line}</li>
            ))}
          </ul>
        </div>
      ))}
      {card.bag && (
        <div className="ss-bag">
          {card.bag.items.map((item) => (
            <div key={item.name} className="ss-bagrow">
              {/* eslint-disable-next-line @next/next/no-img-element */}
              <img src={photo(item.photo)} alt="" width={44} height={44} />
              <div>
                <b>{item.name}</b>
                <span>{item.sub}</span>
              </div>
              <strong>{item.price}</strong>
            </div>
          ))}
          <div className="ss-bagtotal">
            <span>Total</span>
            <b>{card.bag.total}</b>
          </div>
        </div>
      )}
      <div className="ss-cardbtns">
        <span className="ss-ok" data-hot="card-ok">
          {card.ok}
        </span>
        <span className="ss-no">{card.no}</span>
      </div>
    </div>
  );
}

export function MissionCard({ view }: { view: ShowView }) {
  const m = view.mission;
  if (!m) return null;
  const mission = MISSIONS[view.chapter];
  const waiting = m.st.indexOf("wait");
  const pill = m.state === "done" ? "Done" : m.state === "waiting" ? mission.steps[waiting]?.card?.kicker : "Working";
  return (
    <div className="ss-mission" data-state={m.state}>
      <div className="ss-mhead">
        <i className="ss-mdot" />
        <b>{mission.title}</b>
        <span className="ss-pill">{pill}</span>
      </div>
      <div className="ss-segs" aria-hidden="true">
        {m.st.map((state, i) => (
          <i key={i} data-s={state} />
        ))}
      </div>
      <ol className="ss-steps">
        {mission.steps.map((step, i) => {
          const state = m.st[i];
          const started = state === "run" || state === "done";
          return (
            <Fragment key={step.t}>
              <li data-s={state} data-focus={state === "run" ? "step" : undefined}>
                <StepIcon state={state} />
                <div>
                  <b>{step.t}</b>
                  {started && <span className="ss-ssub">{state === "done" ? step.done : `${step.doing}…`}</span>}
                  {started && (
                    <span className="ss-site">
                      <FavBadge fav={step.site.fav} size={14} />
                      {step.site.name}
                    </span>
                  )}
                </div>
              </li>
              {state === "wait" && step.card && <ApprovalCard card={step.card} index={i} total={mission.steps.length} />}
            </Fragment>
          );
        })}
      </ol>
      {m.state === "done" ? (
        <div className="ss-summary" data-focus="card">
          <span>
            <Icon name="check" size={13} stroke={3} /> Done
          </span>
          <p>{mission.summary}</p>
        </div>
      ) : (
        <div className="ss-mctl" aria-hidden="true">
          <span>Pause</span>
          <span>Stop</span>
          <span className="ss-follow">
            <i />
            Follow on screen
          </span>
        </div>
      )}
    </div>
  );
}
