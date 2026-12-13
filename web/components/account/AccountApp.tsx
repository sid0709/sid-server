"use client";

import { useCallback, useEffect, useState } from "react";
import { saved } from "../../lib/account/flows";
import AccountPanel from "./AccountPanel";
import AuthForm, { type Mode } from "./AuthForm";
import RecoveryStep from "./RecoveryStep";

type View =
  | { kind: "loading" }
  | { kind: "form"; mode: Mode }
  | { kind: "recovery"; recoveryKey: string; emailVerification: string }
  | { kind: "account" };

// The /account/ page's steps: the form (create or sign in), the recovery key after creating, then the account.
export default function AccountApp() {
  const [view, setView] = useState<View>({ kind: "loading" });

  useEffect(() => {
    setView(saved() ? { kind: "account" } : { kind: "form", mode: location.hash === "#sign-in" ? "sign-in" : "sign-up" });
  }, []);

  const signedOut = useCallback(() => setView({ kind: "form", mode: "sign-in" }), []);

  switch (view.kind) {
    case "loading":
      return <div className="account-card" aria-busy="true" />;
    case "form":
      return (
        <AuthForm
          mode={view.mode}
          onMode={(mode) => {
            history.replaceState(null, "", mode === "sign-in" ? "#sign-in" : "#create");
            setView({ kind: "form", mode });
          }}
          onSignedUp={(made) => setView({ kind: "recovery", ...made })}
          onSignedIn={() => setView({ kind: "account" })}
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
