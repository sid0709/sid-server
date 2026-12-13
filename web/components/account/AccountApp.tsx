"use client";

import { useCallback, useEffect, useState } from "react";
import { explain } from "../../lib/account/api";
import { saved } from "../../lib/account/flows";
import { signInWithGoogle } from "../../lib/account/provider";
import AccountPanel from "./AccountPanel";
import AuthForm, { type Mode } from "./AuthForm";
import GoogleButton from "./GoogleButton";
import GoogleSignUp from "./GoogleSignUp";
import RecoveryStep from "./RecoveryStep";

type View =
  | { kind: "loading" }
  | { kind: "start"; mode: Mode; password: boolean }
  | { kind: "google-sign-up"; ticket: string; email: string | null }
  | { kind: "recovery"; recoveryKey: string; emailVerification: string }
  | { kind: "account" };

// The /account/ page's steps: Continue with Google (or an email and password), the offer to create the account when
// Google's has none, the recovery key after a password sign-up, then the account.
export default function AccountApp() {
  const [view, setView] = useState<View>({ kind: "loading" });
  const [error, setError] = useState("");

  useEffect(() => {
    const hash = location.hash;
    setView(
      saved()
        ? { kind: "account" }
        : { kind: "start", mode: hash === "#sign-in" ? "sign-in" : "sign-up", password: hash === "#password" },
    );
  }, []);

  const signedOut = useCallback(() => setView({ kind: "start", mode: "sign-in", password: false }), []);

  const google = useCallback(async (idToken: string, nonce: string) => {
    setError("");
    try {
      const signed = await signInWithGoogle(idToken, nonce);
      setView(signed.kind === "none" ? { kind: "google-sign-up", ticket: signed.ticket, email: signed.email } : { kind: "account" });
    } catch (failure) {
      setError(explain(failure));
    }
  }, []);

  switch (view.kind) {
    case "loading":
      return <div className="account-card" aria-busy="true" />;
    case "start":
      return (
        <div className="account-stack">
          <div className="account-card">
            <h2>Continue with Google</h2>
            <p>
              Google says who you are; your Sid apps keep the keys. The website never sees them, and your synced data
              stays end-to-end encrypted.
            </p>
            <GoogleButton onToken={google} />
            {error && (
              <p className="account-error" role="alert">
                {error}
              </p>
            )}
          </div>
          <details className="account-password" open={view.password}>
            <summary>Use an email and password instead</summary>
            <AuthForm
              mode={view.mode}
              onMode={(mode) => {
                history.replaceState(null, "", mode === "sign-in" ? "#sign-in" : "#create");
                setView({ kind: "start", mode, password: true });
              }}
              onSignedUp={(made) => setView({ kind: "recovery", ...made })}
              onSignedIn={() => setView({ kind: "account" })}
            />
          </details>
        </div>
      );
    case "google-sign-up":
      return (
        <GoogleSignUp
          ticket={view.ticket}
          email={view.email}
          onMade={() => setView({ kind: "account" })}
          onCancel={() => setView({ kind: "start", mode: "sign-up", password: false })}
        />
      );
    case "recovery":
      return (
        <RecoveryStep
          recoveryKey={view.recoveryKey}
          emailVerification={view.emailVerification}
          onDone={() => setView({ kind: "account" })}
        />
      );
    case "account":
      return <AccountPanel onSignedOut={signedOut} />;
  }
}
