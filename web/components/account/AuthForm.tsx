"use client";

import { type FormEvent, useEffect, useState } from "react";
import { explain } from "../../lib/account/api";
import { serverInfo, signIn, signUp } from "../../lib/account/flows";

export type Mode = "sign-up" | "sign-in";

type Props = {
  mode: Mode;
  onMode: (mode: Mode) => void;
  onSignedUp: (made: { recoveryKey: string; emailVerification: string }) => void;
  onSignedIn: () => void;
};

const MIN_PASSWORD = 8;

// Create an account or sign in. Both make their keys in the worker (lib/account/keys.ts) before anything is sent.
export default function AuthForm({ mode, onMode, onSignedUp, onSignedIn }: Props) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [again, setAgain] = useState("");
  const [invite, setInvite] = useState("");
  const [closed, setClosed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const signingUp = mode === "sign-up";

  useEffect(() => {
    serverInfo()
      .then((info) => setClosed(info.registration === "closed" || Boolean(info.invite)))
      .catch(() => {});
  }, []);

  useEffect(() => setError(""), [mode]);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (signingUp && password.length < MIN_PASSWORD) return setError(`Use at least ${MIN_PASSWORD} characters.`);
    if (signingUp && password !== again) return setError("The two passwords are not the same.");
    setBusy(true);
    setError("");
    try {
      if (signingUp) onSignedUp(await signUp(email, password, invite));
      else {
        await signIn(email, password);
        onSignedIn();
      }
      setPassword("");
      setAgain("");
    } catch (failure) {
      setError(explain(failure));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="account-card">
      <div className="account-tabs" role="tablist" aria-label="Account">
        {(["sign-up", "sign-in"] as const).map((choice) => (
          <button
            key={choice}
            type="button"
            role="tab"
            aria-selected={mode === choice}
            data-on={mode === choice || undefined}
            onClick={() => onMode(choice)}
          >
            {choice === "sign-up" ? "Create account" : "Sign in"}
          </button>
        ))}
      </div>

      <form className="account-form" onSubmit={submit}>
        <label className="field">
          <span>Email</span>
          <input type="email" autoComplete="email" required value={email} onChange={(e) => setEmail(e.target.value)} />
        </label>
        <label className="field">
          <span>Password</span>
          <input
            type="password"
            autoComplete={signingUp ? "new-password" : "current-password"}
            required
            minLength={signingUp ? MIN_PASSWORD : undefined}
            value={password}
            onChange={(e) => setPassword(e.target.value)}
          />
        </label>
        {signingUp && (
          <label className="field">
            <span>Password again</span>
            <input
              type="password"
              autoComplete="new-password"
              required
              value={again}
              onChange={(e) => setAgain(e.target.value)}
            />
          </label>
        )}
        {signingUp && closed && (
          <label className="field">
            <span>Invite code</span>
            <input value={invite} onChange={(e) => setInvite(e.target.value)} autoComplete="off" />
          </label>
        )}
        {error && (
          <p className="account-error" role="alert">
            {error}
          </p>
        )}
        <button type="submit" className="btn btn-primary" disabled={busy}>
          {busy ? "Making keys on this device…" : signingUp ? "Create account" : "Sign in"}
        </button>
        <p className="account-note">
          {signingUp
            ? "Choose a password you will remember: nobody, Sid included, can reset it. The next step gives you a recovery key for the day you forget it."
            : "Forgot your password? Open Sid, then Settings > Sid Account, and use your recovery key."}
        </p>
      </form>
    </div>
  );
}
