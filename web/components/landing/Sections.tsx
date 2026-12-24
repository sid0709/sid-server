import Link from "next/link";
import { DOWNLOADS } from "../../lib/site";
import { SID_MARK_PATH, SID_MARK_VIEWBOX } from "../sid-mark";
import Icon from "./Icon";
import SidShow from "../sidwindow/SidShow";
import Motion from "./Motion";

export function DownloadActions({ watch = false }: { watch?: boolean }) {
  return <div className="actions">
    <a className="pill" href={DOWNLOADS.mac} download><Icon name="apple"/>Download for Mac</a>
    <a className="pill" href={DOWNLOADS.windows} download><Icon name="win"/>Download for Windows</a>
    {watch && <a className="pill secondary" href="#showcase" id="watch"><Icon name="play"/>See Sid in action</a>}
  </div>;
}

export function Hero() {
  return <section id="home" aria-labelledby="slogan">
    <div id="field" role="img" aria-label="The Sid sloth logo, drawn with moving zeros and ones. Move your pointer or tap to scatter the digits.">
      <svg id="planes" aria-hidden="true"/>
      <svg id="backup" viewBox={SID_MARK_VIEWBOX} aria-hidden="true"><path fillRule="evenodd" d={SID_MARK_PATH}/></svg>
      <canvas id="binary" aria-hidden="true"/>
    </div>
    <div className="intro">
      <h1 id="slogan">Sid will make you <span>another sid</span></h1>
      <p>A browser with an AI agent built in. Sid works in your own tabs, on sites where you’re already signed in.</p>
      <DownloadActions watch/>
    </div>
    <div className="hints">
      <button id="scatter" title="Scatter and regroup the digits" aria-label="Scatter and regroup the digits"><Icon name="cursor"/><span>Move your cursor or click the logo</span></button>
      <button id="motion" title="Pause animation" aria-label="Pause animation"><span data-pause><Icon name="pause"/></span><span data-play hidden><Icon name="play"/></span></button>
    </div>
  </section>;
}

export function Showcase() {
  return <section className="show" id="showcase">
    <div className="inner">
      <div className="center showcopy">
        <h2>See Sid in action</h2>
        <p className="lead">Choose a task and watch Sid work across tabs. In the meeting demo, you decide whether to send the invite.</p>
      </div>
      <SidShow picker landing/>
    </div>
  </section>;
}

export const lessons = [
  { name: "Read", icon: "eye", from: "Your tabs", to: "Page map", text: "The harness teaches the model how to use your browser. Sid pairs a screenshot with a map of the page so the agent can find a free slot on your calendar." },
  { name: "Act", icon: "layers", from: "Model", to: "Browser", text: "Built-in skills guide the agent across sites. Sid checks the guests’ calendars and drafts a meeting invite. In Ask first mode, it waits for your approval." },
  { name: "Verify", icon: "shield", from: "Result", to: "Evidence", text: "After you approve, Sid reopens the event and checks both names against the guest list. If something is missing, the harness gives the model a chance to fix it." },
] as const;

export function Harness() {
  return <section id="harness" aria-label="The Sid harness">
    <div className="pin">
      <div className="manifest center">
        <h2>It's the harness, stupid</h2>
        <p>Browser agents don't fail because the model is dumb. They fail because the harness around it is.</p>
      </div>
      <div className="circuit"><canvas id="engine" aria-hidden="true"/><div className="io"><span id="from">{lessons[0].from}</span><span id="to">{lessons[0].to}</span></div></div>
      <div className="sequence center">
        <div id="steps" className="seg" role="group" aria-label="How Sid's harness works">
          {lessons.map((lesson, i) => <button key={lesson.name} aria-pressed={i === 0}><Icon name={lesson.icon}/>{lesson.name}</button>)}
        </div>
        <div id="lesson" aria-live="polite">{lessons.map((lesson,i) => <p key={lesson.name} hidden={i !== 0}>{lesson.text}</p>)}</div>
      </div>
    </div>
  </section>;
}

export function Controls() {
  return <section className="inner controls" id="control">
    <div>
      <h2>You stay in control</h2>
      <p className="lead">Choose the model, decide what Sid can do, and take over any tab when you like.</p>
      <Link className="lineLink" href="/security/">How private sync works</Link>
      <svg className="marginArt" id="stack" viewBox="-75 -75 150 150" aria-hidden="true"/>
    </div>
    <div className="chapters">
      <details open><summary><Icon name="settings"/>Four permission modes</summary>
        <dl>
          <dt>Read only</dt><dd>Search and read without typing or submitting.</dd>
          <dt>Ask first</dt><dd>Get a prompt before Sid commits you to something, like sending an invitation.</dd>
          <dt>Step by step</dt><dd>Approve each important step.</dd>
          <dt>Auto</dt><dd>Let Sid make decisions within your instructions.</dd>
        </dl>
      </details>
      <details><summary><Icon name="layers"/>Your model and your plan</summary><p>Sid is free. Bring an OpenRouter or OpenAI key and pay the provider for usage. You can also use a Claude plan through Claude Code. ChatGPT through Codex is listed as untested in this release.</p></details>
      <details><summary><Icon name="lock"/>Privacy and passwords</summary><p>Sid blocks ads, trackers, and third-party cookies by default. You can enable end-to-end encryption for sync. Key Vault fills saved secrets on sites you allow without showing their values to the model.</p></details>
      <details><summary><Icon name="tabs"/>Tabs, extensions, and routines</summary><p>Keep your Chrome Web Store extensions, switch to vertical tabs, or put two tabs side by side. Save preferences in Memory Vault and schedule repeat tasks with Routines.</p></details>
    </div>
  </section>;
}

export function Download() {
  return <section id="download" className="center">
    <svg id="finishOrbit" aria-hidden="true" viewBox="-260 -82 520 164">
      <g opacity=".62">{Array.from({length: 10}, (_,i) => <ellipse key={i} rx={126+8*i} ry={32+i*1.4} transform={`rotate(${(i-5)*1.74})`}/>)}</g>
      <circle r="44" fill="white" stroke="none"/>
      <svg width="58" height="58" x="-29" y="-29" viewBox={SID_MARK_VIEWBOX}><path d={SID_MARK_PATH} fill="currentColor" stroke="none" fillRule="evenodd"/></svg>
    </svg>
    <h2>Download Sid</h2>
    <p className="lead">Free for Mac and Windows. Bring your own model key or plan.</p>
    <DownloadActions/>
    <Motion/>
  </section>;
}
