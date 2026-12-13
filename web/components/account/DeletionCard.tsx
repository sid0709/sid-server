"use client";

import { type FormEvent, useState } from "react";
import { explain } from "../../lib/account/api";
import { type AccountInfo, deleteAccount } from "../../lib/account/flows";
import { cancelDeletion, deleteWithGoogle } from "../../lib/account/provider";
import GoogleButton from "./GoogleButton";

const when = (seconds: number) =>
  new Date(seconds * 1000).toLocaleString(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });

type Props = {
  account: AccountInfo;
  /** The account is gone. */
  onGone: () => void;
  /** A deletion was asked for or cancelled: load the account again. */
  onChanged: () => void;
};

// Deleting the account (docs/federated-sign-in.md 4.6). The password deletes at once. Google alone does not: the
// website holds no key, so a Sid app that holds one must confirm, or, when none was used in 30 days, the service
// waits 72 hours. Until then, any device can keep the account.
export default function DeletionCard({ account, onGone, onChanged }: Props) {
  const [open, setOpen] = useState(false);
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const hasPassword = account.password !== false;
  const waiting = account.deletion;

  const act = async (work: () => Promise<void>) => {
    setBusy(true);
    setError("");
    try {
      await work();
    } catch (failure) {
      setError(explain(failure));
    } finally {
      setBusy(false);
    }
  };

  const withPassword = (event: FormEvent) => {
    event.preventDefault();
    act(async () => {
      await deleteAccount(password);
      setPassword("");
      onGone();
    });
  };

  const withGoogle = (token: string, nonce: string) =>
    act(async () => {
      const asked = await deleteWithGoogle(token, nonce);
      if (asked) onChanged();
      else onGone();
    });

  const keep = () =>
    act(async () => {
      await cancelDeletion();
      onChanged();
    });

  const failure = error && (
    <p className="account-error" role="alert">
      {error}
    </p>
  );

  if (waiting) {
    return (
      <div className="account-card danger-zone" aria-live="polite">
        {waiting.status === "scheduled" && waiting.due_at ? (
          <>
            <h3>This account will be deleted on {when(waiting.due_at)}</h3>
            <p>
              No Sid app that holds the account&apos;s keys was used in the last 30 days to confirm it, so the service
              waits 72 hours. Everything the service keeps for the account goes then, on every device.
            </p>
          </>
        ) : (
          <>
            <h3>Deletion waits for your Mac or iPhone</h3>
            <p>
              Open Sid on a Mac or iPhone signed in to this account and confirm there, with Touch ID or Face ID. The
              request lapses on {when(waiting.expires_at)} if no device confirms it.
            </p>
          </>
        )}
        <p className="account-note">Not you? Keep the account, then secure your Google account.</p>
        <button type="button" className="btn btn-secondary" disabled={busy} onClick={keep}>
          {busy ? "Keeping…" : "Keep account"}
        </button>
        {failure}
      </div>
    );
  }

  return (
    <div className="account-card danger-zone">
      <h3>Delete account</h3>
      {!open ? (
        <>
          <p>Deletes the account and everything the service keeps for it, on every device. It cannot be undone.</p>
          <button type="button" className="btn btn-danger" onClick={() => setOpen(true)}>
            Delete account…
          </button>
        </>
      ) : hasPassword ? (
        <form className="account-form" onSubmit={withPassword}>
          <label className="field">
            <span>Your password, to confirm</span>
            <input
              type="password"
              autoComplete="current-password"
              required
              value={password}
              onChange={(e) => setPassword(e.target.value)}
            />
          </label>
          <div className="account-row">
            <button type="submit" className="btn btn-danger" disabled={busy}>
              {busy ? "Deleting…" : "Delete my account for good"}
            </button>
            <button type="button" className="btn btn-secondary" onClick={() => setOpen(false)}>
              Cancel
            </button>
          </div>
        </form>
      ) : (
        <>
          <p>
            Sign in with Google again to ask for the deletion. Then confirm it in Sid on your Mac or iPhone; without a
            device used in the last 30 days, the account goes after 72 hours.
          </p>
          <GoogleButton text="continue_with" onToken={withGoogle} />
          <button type="button" className="btn btn-secondary" onClick={() => setOpen(false)}>
            Cancel
          </button>
        </>
      )}
      {failure}
    </div>
  );
}
