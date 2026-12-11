import type { ReactNode } from "react";
import { vars } from "../../lib/css";

// The six preview panes of the agent stage, in the order of the numbered list next to them. Rows rise in one by one
// each time a pane is shown (CSS, keyed on --i).

const row = (i: number) => vars({ "--i": i });

export const agentPanes: ReactNode[] = [
  <>
    <div className="stage-title">01 · Multi-tab synthesis &amp; page actions</div>
    <div className="profile-pills" style={row(0)}>
      <span className="profile-pill active">@tab1 Vendor Quote.pdf</span>
      <span className="profile-pill active">@tab2 Procurement Form</span>
      <span className="profile-pill">@tab3 Email Thread</span>
    </div>
    <div className="agent-msg" style={row(1)}>
      <strong>Task</strong>
      <span>&quot;Compare the two quotes, attach the lower PDF, and fill the vendor total.&quot;</span>
    </div>
    <div className="diary-row" style={row(2)}>
      <span>Clicked &quot;Add attachment&quot; → quote_b.pdf</span>
      <code data-ok>Done</code>
    </div>
    <div className="diary-row" style={row(3)}>
      <span>Typed &quot;$4,280.00&quot; into Amount</span>
      <code data-ok>Done</code>
    </div>
    <div className="stage-sources" style={row(4)}>
      Sources: Vendor Quote.pdf (p. 2) · Email Thread #14
    </div>
  </>,

  <>
    <div className="stage-title">02 · Screen region lasso &amp; inline rewrite</div>
    <div className="lasso-box" style={row(0)}>
      <div className="lasso-label">Circled screen region · Q3 Latency Chart</div>
      <svg width="100%" height="64" viewBox="0 0 280 64" fill="none" aria-hidden="true">
        <polyline
          className="chart-line"
          pathLength="1"
          points="8,52 64,44 118,47 168,22 220,27 270,12"
          stroke="var(--accent)"
          strokeWidth="2.5"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
        <circle className="chart-dot" cx="270" cy="12" r="4.5" fill="var(--accent)" />
      </svg>
      <div className="lasso-answer">
        &quot;Why did p95 spike around Oct 14?&quot; → <em>Batch index rebuild in tab 2.</em>
      </div>
    </div>
    <div className="field-mock filled" style={row(1)}>
      <span>Inline text field rewrite · Draft reply</span>
      &quot;Thanks for flagging this. We traced the Oct 14 spike to the nightly index rebuild and moved it
      off-peak.&quot;
    </div>
  </>,

  <>
    <div className="stage-title">03 · Form filling &amp; question card</div>
    <div className="question-card question-card-static" style={row(0)}>
      <div className="question-card-title">Missing info · Sid paused</div>
      <div className="question-text">
        This customs form asks for your preferred delivery window. Which should I enter?
      </div>
      <input
        id="stage-question-reply"
        className="question-input"
        type="text"
        defaultValue="Weekday mornings, 9am–12pm"
        aria-label="Question card reply"
      />
    </div>
    <div className="diary-row" style={row(1)}>
      <span>Filled Name, Address, Phone from Vault</span>
      <code data-ok>3/4 fields</code>
    </div>
    <div className="diary-row" style={row(2)}>
      <span>Waiting for your answer before continuing</span>
      <code data-wait>Paused</code>
    </div>
  </>,

  <>
    <div className="stage-title">04 · Local secret vault (Aside-style protection)</div>
    <div className="secret-panel" style={row(0)}>
      <div className="secret-row">
        <span className="secret-who">What the model sees</span>
        <code className="secret-code">fill(password, <b>key:corp_sso</b>)</code>
      </div>
      <div className="secret-arrow" aria-hidden="true">
        <svg width="16" height="22" viewBox="0 0 16 22" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
          <path d="M8 2v16M3 13l5 5 5-5" />
        </svg>
        <span>Sid injects it locally</span>
      </div>
      <div className="secret-row">
        <span className="secret-who">What the page gets</span>
        <span className="secret-dots" aria-label="Hidden password">
          ••••••••••••
        </span>
      </div>
      <p className="secret-note">
        The language model only sees the reference key. Sid fills the real credential locally inside the page.
      </p>
      <div className="secret-keys">
        <span className="secret-pill">key:corp_sso</span>
        <span className="secret-pill">key:stripe_test</span>
      </div>
    </div>
  </>,

  <>
    <div className="stage-title">05 · Run diary, screenshots &amp; sources</div>
    <div className="diary-row" style={row(0)}>
      <span>1. Snapshot taken · checkout.example</span>
      <code>00:01s</code>
    </div>
    <div className="diary-row" style={row(1)}>
      <span>2. Filled 6 fields from Memory Vault</span>
      <code>00:03s</code>
    </div>
    <div className="diary-row" style={row(2)}>
      <span>3. Attached receipt.pdf · screenshot saved</span>
      <code>00:05s</code>
    </div>
    <div className="diary-row" style={row(3)}>
      <span>4. Waiting on manual review (Ask-before-acting)</span>
      <code data-wait>00:06s</code>
    </div>
    <div className="stage-buttons" style={row(4)}>
      <span className="mini-btn">Pause</span>
      <span className="mini-btn">Take over</span>
      <span className="mini-btn accent">Continue</span>
    </div>
  </>,

  <>
    <div className="stage-title">06 · Model routing &amp; master AI switch</div>
    <div className="model-row" style={row(0)}>
      <span>Driving (clicks &amp; forms)</span>
      <span>Claude / ChatGPT plan</span>
    </div>
    <div className="model-row" style={row(1)}>
      <span>Planning</span>
      <span>OpenRouter</span>
    </div>
    <div className="model-row" style={row(2)}>
      <span>Summaries (local)</span>
      <span>Ollama</span>
    </div>
    <div className="model-row" style={row(3)}>
      <span>Images &amp; screen regions</span>
      <span>OpenAI Vision</span>
    </div>
    <div className="model-row model-master" style={row(4)}>
      <span>Master AI switch</span>
      <span>
        <i className="switch-dot" aria-hidden="true"></i>ON · Off in Private windows
      </span>
    </div>
  </>,
];
