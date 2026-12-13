"use client";

import { type FormEvent, useEffect, useState } from "react";
import { explain } from "../../lib/account/api";
import { serverInfo } from "../../lib/account/flows";
import { signUpWithGoogle } from "../../lib/account/provider";

type Props = {
  ticket: string;
  email: string | null;
  onMade: () => void;
  onCancel: () => void;
};

// The Google account has no Sid account: make one. The website makes no keys; the first Sid app that signs in with
// the same Google account makes them and shows the recovery key.
export default function GoogleSignUp({ ticket, email, onMade, onCancel }: Props) {
  const [invite, setInvite] = useState("");
  const [needsInvite, setNeedsInvite] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    serverInfo()
      .then((info) => setNeedsInvite(info.registration === "closed" || Boolean(info.invite)))
      .catch(() => {});
  }, []);

  const create = async (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError("");
    try {
      await signUpWithGoogle(ticket, email, invite);
      onMade();
    } catch (failure) {
      setError(explain(failure));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="account-card">
      <h2>Create your Sid account</h2>
      <p>{email ? <>No Sid account uses {email} yet.</> : <>No Sid account uses this Google account yet.</>}</p>
      <form className="account-form" onSubmit={create}>
        {needsInvite && (
          <label className="field">
            <span>Invite code</span>
            <input value={invite} onChange={(e) => setInvite(e.target.value)} autoComplete="off" required />
          </label>
        )}
        {error && (
          <p className="account-error" role="alert">
            {error}
          </p>
        )}
        <div className="account-row">
          <button type="submit" className="btn btn-primary" disabled={busy}>
            {busy ? "Creating…" : "Create account"}
          </button>
          <button type="button" className="btn btn-secondary" onClick={onCancel}>
            Cancel
          </button>
        </div>
        <p className="account-note">
          The website makes no keys. Next, open Sid on your Mac or iPhone and choose Continue with Google in Settings
          &gt; Sid Account: that device makes your account&apos;s keys and shows a recovery key to keep.
        </p>
      </form>
    </div>
  );
}
