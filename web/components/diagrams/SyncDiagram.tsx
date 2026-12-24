"use client";

// One record's way from one device, through a server that cannot read it, to another. The visitor can ask what the
// server knows, and can have it change a record to see it refused.

import { useRef, useState } from "react";
import { useCanvas, type Frame } from "./canvas";
import Diagram from "./Diagram";
import { paintSync, syncSize, type Sim } from "./sync-parts";

const NOTES = {
  enc: "Your Mac encrypts the record before it leaves.",
  up: "What travels to the server is unreadable, and padded to fixed steps so length gives little away.",
  down: "The server passes the sealed record to your other device.",
  dec: "Your Windows PC has the same account key, so it can open it.",
  bad1: "Now the server will change one character of this record.",
  bad2: "The server changed the record on the way.",
  bad3: "The check failed, so the Windows PC skipped the record and kept what it had.",
  still: "Records are encrypted on one device, stored sealed on the server, and opened on your other device.",
};
export type Phase = keyof typeof NOTES;

const fresh = (): Sim => ({ start: null, n: -1, sent: [0, 0, 0], held: [0, 0, 0], got: [0, 0, 0], tamper: false, bad: false });

export default function SyncDiagram() {
  const [server, setServer] = useState(false);
  const [phase, setPhase] = useState<Phase>("still");
  const sim = useRef<Sim>(fresh());
  const shown = useRef<Phase>("still");

  const draw = (frame: Frame) => {
    const next = paintSync(frame, sim.current, server);
    if (next !== shown.current) {
      shown.current = next;
      setPhase(next);
    }
  };
  const { ref, redraw } = useCanvas(syncSize, draw);
  const view = (value: boolean) => {
    setServer(value);
    requestAnimationFrame(redraw);
  };

  return (
    <Diagram
      canvas={ref}
      label="Animation: a record is encrypted on your Mac, stored unreadable on the Sid server, and decrypted on your Windows PC."
      buttons={[
        { text: "Watch it sync", on: !server, pick: () => view(false) },
        { text: "What the server knows", on: server, pick: () => view(!server) },
        {
          text: "Try tampering with a record",
          on: false,
          pick: () => {
            const s = sim.current;
            // The next record starts now, and the server spoils it.
            s.tamper = true;
            s.start = performance.now() - (s.n + 1) * 4600;
            view(false);
          },
        },
      ]}
      note={NOTES[phase]}
    />
  );
}
