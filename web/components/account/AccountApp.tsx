"use client";

import { useCallback, useEffect, useState } from "react";
import { explain } from "../../lib/account/api";
import { saved } from "../../lib/account/flows";
import { signInWithGoogle } from "../../lib/account/provider";
import AccountPanel from "./AccountPanel";
import GoogleButton from "./GoogleButton";
import GoogleSignUp from "./GoogleSignUp";

type View =
  | { kind: "loading" }
  | { kind: "start" }
  | { kind: "google-sign-up"; ticket: string; email: string | null }
  | { kind: "account" };

// The /account/ page's steps: Continue with Google, the offer to create the account when Google's has none, then the
// account. A Sid account signs in only with a provider, and for now only with Google: there is no email and password
// form (the owner's rule, 2026-12-15).
export default function AccountApp() {
  const [view, setView] = useState<View>({ kind: "loading" });
  const [error, setError] = useState("");

  useEffect(() => {
    setView(saved() ? { kind: "account" } : { kind: "start" });
  }, []);

  const signedOut = useCallback(() => setView({ kind: "start" }), []);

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
        </div>
      );
    case "google-sign-up":
      return (
        <GoogleSignUp
          ticket={view.ticket}
          email={view.email}
          onMade={() => setView({ kind: "account" })}
          onCancel={() => setView({ kind: "start" })}
        />
      );
    case "account":
      return <AccountPanel onSignedOut={signedOut} />;
  }
}
