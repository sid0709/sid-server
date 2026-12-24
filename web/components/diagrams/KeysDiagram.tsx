"use client";

// How a password becomes keys, in four steps the diagram walks through until the visitor holds one.

import { useRef, useState } from "react";
import { useCanvas, type Frame } from "./canvas";
import Diagram from "./Diagram";
import { keysSize, paintKeys } from "./keys-parts";

const STEPS = ["1. Stretch", "2. Split", "3. Sign in", "4. Lock"];
const NOTES = [
  "Your password is turned into a master key on your own device. Argon2id makes each guess slow and memory-hungry.",
  "The master key splits into two keys. Neither can be worked out from the other.",
  "Only the sign-in key is sent. The password and the wrapping key never leave your device.",
  "The account key that encrypts your data is locked before it is stored. The server holds it and cannot open it.",
];

export default function KeysDiagram() {
  const [step, setStep] = useState(0);
  const auto = useRef(true);
  const start = useRef<number | null>(null);

  const draw = ({ c, narrow, still, now }: Frame) => {
    start.current ??= now;
    const t = still ? 0 : now - start.current;
    let at = step;
    if (auto.current && !still) {
      at = Math.floor(t / 4200) % 4;
      if (at !== step) setStep(at);
    }
    paintKeys(c, narrow, still, t, at);
  };
  const { ref, redraw } = useCanvas(keysSize, draw);

  return (
    <Diagram
      canvas={ref}
      label="Diagram: your password becomes a sign-in key that is sent, and a wrapping key that stays on your device and locks the account key."
      buttons={STEPS.map((name, i) => ({
        text: name,
        on: step === i,
        pick: () => {
          auto.current = false;
          setStep(i);
          requestAnimationFrame(redraw);
        },
      }))}
      note={NOTES[step]!}
    />
  );
}
