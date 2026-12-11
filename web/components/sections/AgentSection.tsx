"use client";

import { useEffect, useRef, useState } from "react";
import { useReducedMotion } from "../../lib/motion";
import { agentPanes } from "./AgentPanes";

const STEP_MS = 7000;

const steps = [
  {
    title: "Summarize or ask across one page or several tabs",
    text: "Pull answers from the page you are reading or select multiple tabs at once. Sid acts inside the page: clicks, types, navigates, and attaches files.",
  },
  {
    title: "Circle a region, select text, or rewrite in place",
    text: "Highlight text or circle any region on screen and ask about it. Rewrite text directly inside any text field without copy-pasting.",
  },
  {
    title: "Fills forms, asks with a question card",
    text: "Uses your own stored info and files to fill forms. If anything is missing, Sid pauses and puts a clean question card in front of you.",
  },
  {
    title: "Passwords and secrets stay out of the model",
    text: "Your passwords and tokens are never sent to the model. Sid refers to them by key name only and injects them locally.",
  },
  {
    title: "Sources, run diary, and hand-off controls",
    text: "Stop, pause, take over by hand, then continue. Pick Read-only or Ask-before-acting. Every answer lists its sources, and a run diary saves steps and screenshots.",
  },
  {
    title: "Pick your own model — or flip one switch off",
    text: "Use an OpenRouter or OpenAI key, a Claude or ChatGPT plan you already pay for, or Ollama locally. Assign different models for driving, planning, summaries, and images. One switch turns all AI off, and there is no agent in Private windows.",
  },
];

export default function AgentSection() {
  const reduced = useReducedMotion();
  const [selected, setSelected] = useState(0);
  const [auto, setAuto] = useState(true);
  const [onScreen, setOnScreen] = useState(false);
  const [hovering, setHovering] = useState(false);
  const sectionRef = useRef<HTMLElement>(null);
  const bar = useRef<HTMLSpanElement>(null);
  const elapsed = useRef(0);

  useEffect(() => {
    const el = sectionRef.current;
    if (!el) return;
    const observer = new IntersectionObserver(([entry]) => setOnScreen(entry.isIntersecting), { threshold: 0.35 });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  // The tour plays by itself while the section is on screen, until the visitor picks a step.
  const running = auto && onScreen && !hovering && !reduced;
  useEffect(() => {
    if (!running) return;
    let frame = 0;
    let last = performance.now();
    const tick = (now: number) => {
      elapsed.current += now - last;
      last = now;
      const progress = Math.min(1, elapsed.current / STEP_MS);
      bar.current?.style.setProperty("--p", String(progress));
      if (progress >= 1) {
        elapsed.current = 0;
        setSelected((s) => (s + 1) % steps.length);
        return;
      }
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [running, selected]);

  const choose = (index: number) => {
    elapsed.current = 0;
    setAuto(false);
    setSelected(index);
  };

  return (
    <section id="agent" ref={sectionRef}>
      <div className="container">
        <div className="section-head" data-reveal>
          <span className="eyebrow">⌘K · MEET THE AGENT</span>
          <h2>
            Press ⌘K. Describe the task. <span className="grad">Stay in control.</span>
          </h2>
          <p className="section-lead">
            The agent lives inside Sid. It clicks, types, navigates, and attaches files right in front of you while you
            decide when it acts.
          </p>
        </div>

        <div
          className="dia-split"
          data-reveal
          onPointerEnter={() => setHovering(true)}
          onPointerLeave={() => setHovering(false)}
        >
          <div className="numbered-list" role="tablist" aria-label="Agent capabilities" data-auto={auto && !reduced}>
            {steps.map((step, index) => (
              <button
                key={step.title}
                className="step-btn"
                role="tab"
                id={`agent-tab-${index + 1}`}
                aria-selected={selected === index}
                aria-controls={`stage-0${index + 1}`}
                type="button"
                onClick={() => choose(index)}
              >
                <span className="step-num">{String(index + 1).padStart(2, "0")}</span>
                <div>
                  <h3>{step.title}</h3>
                  <p>{step.text}</p>
                </div>
                {selected === index ? <span className="step-progress" ref={bar}></span> : null}
              </button>
            ))}
          </div>

          {/* Sticky live agent preview stage */}
          <div className="agent-stage" aria-live="polite">
            <div className="stage-chrome">
              <strong>⌘K Agent Panel</strong>
              <span className="status-chip">Read-only · Ask-before-acting</span>
            </div>

            {agentPanes.map((pane, index) => (
              <div
                key={index}
                id={`stage-0${index + 1}`}
                className={selected === index ? "stage-pane active" : "stage-pane"}
                role="tabpanel"
                aria-labelledby={`agent-tab-${index + 1}`}
              >
                {pane}
              </div>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}
