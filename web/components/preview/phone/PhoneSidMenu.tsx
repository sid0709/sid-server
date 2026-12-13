"use client";

import { PhoneIcon } from "../icons";

// What a long press on Sid's button opens (Browser/SidButton.swift, `aiQuickMenu`): pick an area with the lasso, summarize
// the page, ask by voice, the agent home, a new tab. The system draws it in the app; this is its shape.

type Props = {
  onPage: boolean;
  onLasso: () => void;
  onSummary: () => void;
  onVoice: () => void;
  onNewTab: () => void;
  onClose: () => void;
};

export default function PhoneSidMenu({ onPage, onLasso, onSummary, onVoice, onNewTab, onClose }: Props) {
  const item = (label: string, icon: string, run: () => void, disabled = false) => (
    <button
      type="button"
      role="menuitem"
      disabled={disabled}
      onClick={() => {
        onClose();
        run();
      }}
    >
      <span>{label}</span>
      <PhoneIcon name={icon} size={19} />
    </button>
  );
  return (
    <>
      <div className="pp-menu-scrim" onClick={onClose} aria-hidden="true" />
      <div className="pp-menu pp-glass" role="menu" aria-label="Sid">
        {item("Select an area with a lasso", "lasso", onLasso)}
        {item("Summarize this page in 3 lines", "text", onSummary, !onPage)}
        {item("Ask by voice", "mic", onVoice)}
        {item("Agent home", "route", onVoice)}
        <hr />
        {item("New Tab", "plus", onNewTab)}
      </div>
    </>
  );
}
