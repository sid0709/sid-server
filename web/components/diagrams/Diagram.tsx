import type { Ref } from "react";

type Button = { text: string; on: boolean; pick: () => void };

/** A canvas, the buttons that steer it, and one line that says what it is showing. */
export default function Diagram({ canvas, label, buttons, note }: { canvas: Ref<HTMLCanvasElement>; label: string; buttons: Button[]; note: string }) {
  return (
    <div className="diagram">
      <canvas ref={canvas} role="img" aria-label={label} />
      <div className="diagram-buttons">
        {buttons.map((b) => (
          <button key={b.text} type="button" className="chip" aria-pressed={b.on} onClick={b.pick}>
            {b.text}
          </button>
        ))}
      </div>
      <p className="diagram-note" aria-live="polite">
        {note}
      </p>
    </div>
  );
}
