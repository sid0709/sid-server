"use client";

import { useCallback, useEffect, useState, type ReactNode } from "react";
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
/** `intro` and `note` stand around the steps of signing in; a signed-in person sees their account instead. */
export default function AccountApp({ intro, note }: { intro: ReactNode; note: ReactNode }) {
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

  const signingIn = (step: ReactNode) => (
    <>
      {intro}
      {step}
      {note}
    </>
  );

  switch (view.kind) {
    case "loading":
      return signingIn(<div className="signin-step" aria-busy="true" />);
    case "start":
      return signingIn(
        <div className="signin-step">
          <GoogleButton onToken={google} />
          {error && (
            <p className="account-error" role="alert">
              {error}
            </p>
          )}
        </div>,
      );
    case "google-sign-up":
      return signingIn(
        <GoogleSignUp
          ticket={view.ticket}
          email={view.email}
          onMade={() => setView({ kind: "account" })}
          onCancel={() => setView({ kind: "start" })}
        />,
      );
    case "account":
      return (
        <>
          <header>
            <h1>Your Sid account</h1>
          </header>
          <div className="account-stack">
            <AccountPanel onSignedOut={signedOut} />
          </div>
        </>
      );
  }
}
