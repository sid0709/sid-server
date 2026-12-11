"use client";

import { useEffect, useState } from "react";

export type TypedState = "idle" | "typing" | "done";

type Props = {
  text: string;
  state: TypedState;
  /** Milliseconds per character. */
  speed?: number;
  /** Milliseconds to wait before the first character. */
  delay?: number;
};

/** Shows `text` empty, typed out, or whole, depending on `state`. */
export default function Typed({ text, state, speed = 32, delay = 0 }: Props) {
  const [count, setCount] = useState(state === "done" ? text.length : 0);

  useEffect(() => {
    if (state === "idle") {
      setCount(0);
      return;
    }
    if (state === "done") {
      setCount(text.length);
      return;
    }
    setCount(0);
    let typer: number | undefined;
    const starter = window.setTimeout(() => {
      let shown = 0;
      typer = window.setInterval(() => {
        shown += 1;
        setCount(shown);
        if (shown >= text.length) window.clearInterval(typer);
      }, speed);
    }, delay);
    return () => {
      window.clearTimeout(starter);
      window.clearInterval(typer);
    };
  }, [state, text, speed, delay]);

  return (
    <>
      {text.slice(0, count)}
      {state === "typing" && count < text.length ? <span className="caret" aria-hidden="true" /> : null}
    </>
  );
}
