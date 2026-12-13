"use client";

import { useState } from "react";

type Props = { recoveryKey: string; emailVerification: string; onDone: () => void };

// The recovery key, shown once right after the account is made. It is the only way back in without the password.
export default function RecoveryStep({ recoveryKey, emailVerification, onDone }: Props) {
  const [copied, setCopied] = useState(false);
  const [kept, setKept] = useState(false);

  const copy = () => {
    navigator.clipboard
      .writeText(recoveryKey)
      .then(() => setCopied(true))
      .catch(() => setCopied(false));
  };

  return (
    <div className="account-card">
      <h2>Your account is ready. Keep this recovery key.</h2>
      <p>
        If you forget your password, this key is the only way back into your account: your data is encrypted with keys
        that only your password or this key can open, so nobody, Sid included, can reset it for you. It is shown once.
      </p>
      <div className="recovery-key">
        <code>{recoveryKey}</code>
        <button type="button" className="btn btn-secondary btn-sm" onClick={copy}>
          {copied ? "Copied" : "Copy"}
        </button>
      </div>
      <p className="account-note">Write it down or put it in your password manager, not in a note next to your password.</p>
      {emailVerification === "sent" || emailVerification === "required" ? (
        <p className="account-note">We sent a message to confirm your email address. Open the link in it.</p>
      ) : null}
      <label className="account-check">
        <input type="checkbox" checked={kept} onChange={(e) => setKept(e.target.checked)} />
        <span>I have saved my recovery key somewhere safe</span>
      </label>
      <button type="button" className="btn btn-primary" disabled={!kept} onClick={onDone}>
        Continue
      </button>
    </div>
  );
}
