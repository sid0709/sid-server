import { vars } from "../../lib/css";

// Placeholder numbers, exactly as in the design: the section says so on the page ("Mock / Sample Benchmark Data"),
// and the bars are hatched to match. Replace them with measured results before this is presented as a comparison.

type Bar = { name: string; width: number; value: string; sid?: boolean };
type Metric = { title: string; note: string; bars: Bar[] };

const metrics: Metric[] = [
  {
    title: "Speedometer 3.0",
    note: "Higher is better (Mock)",
    bars: [
      { name: "Sid", width: 91, value: "28.4", sid: true },
      { name: "Browser A", width: 84, value: "26.1" },
      { name: "Browser B", width: 78, value: "24.3" },
    ],
  },
  {
    title: "MotionMark 1.3",
    note: "Higher is better (Mock)",
    bars: [
      { name: "Sid", width: 89, value: "2,640", sid: true },
      { name: "Browser A", width: 82, value: "2,410" },
      { name: "Browser B", width: 72, value: "2,120" },
    ],
  },
  {
    title: "JetStream 2 (JS / Wasm)",
    note: "Higher is better (Mock)",
    bars: [
      { name: "Sid", width: 90, value: "352", sid: true },
      { name: "Browser A", width: 86, value: "336" },
      { name: "Browser B", width: 79, value: "309" },
    ],
  },
  {
    title: "Agentic Task Suite (WebArena-style)",
    note: "Completion % (Mock)",
    bars: [
      { name: "Sid", width: 86, value: "68%", sid: true },
      { name: "DOM Agent", width: 66, value: "52%" },
      { name: "Vision Only", width: 54, value: "43%" },
    ],
  },
];

export default function Benchmarks() {
  return (
    <section id="benchmarks">
      <div className="container">
        <div className="section-head" data-reveal>
          <span className="eyebrow">BENCHMARKS</span>
          <h2>
            Fast pages. <span className="grad">Steady agent runs.</span>
          </h2>
          <p className="section-lead">
            Browser responsiveness and agent reliability side by side. Below is a layout preview using mock benchmark
            data.
          </p>
        </div>

        <div className="bench-card" data-reveal>
          <div className="bench-note" role="note">
            <span>Mock / Sample Benchmark Data — placeholder numbers for layout preview only</span>
          </div>

          <div className="bench-grid">
            {metrics.map((metric) => (
              <div className="bench-metric" key={metric.title}>
                <div className="bench-metric-head">
                  <strong>{metric.title}</strong>
                  <span>{metric.note}</span>
                </div>
                {metric.bars.map((bar, index) => (
                  <div className="bar-row" key={bar.name}>
                    <span>{bar.name}</span>
                    <div className="bar-track">
                      <div
                        className={bar.sid ? "bar-fill sid" : "bar-fill"}
                        style={vars({ "--w": `${bar.width}%`, "--i": index })}
                      ></div>
                    </div>
                    <span className="bar-val">{bar.value}</span>
                  </div>
                ))}
              </div>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}
