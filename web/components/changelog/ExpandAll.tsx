"use client";

import { useState } from "react";

// Opens or closes the note of every change at once. The notes are plain <details>, so the page reads without scripts;
// this button only saves a press on each.
export default function ExpandAll() {
  const [open, setOpen] = useState(false);
  return (
    <button
      type="button"
      className="btn btn-secondary btn-sm cl-expand"
      aria-pressed={open}
      onClick={() => {
        const next = !open;
        document.querySelectorAll<HTMLDetailsElement>(".cl-item details").forEach((item) => {
          item.open = next;
        });
        setOpen(next);
      }}
    >
      {open ? "Collapse all notes" : "Expand all notes"}
    </button>
  );
}
