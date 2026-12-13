"use client";

import { useState } from "react";
import { explain } from "../../lib/account/api";
import type { AccountInfo } from "../../lib/account/flows";
import { linkGoogle, unlinkIdentity } from "../../lib/account/provider";
import GoogleButton from "./GoogleButton";

const PROVIDERS: Record<string, string> = { google: "Google", microsoft: "Microsoft" };

type Props = { account: AccountInfo; onChanged: () => void };

// How the account signs in: its password, if it has one, and the Google accounts linked to it. Linking Google needs a
// fresh Google sign-in; the account's last way in cannot be unlinked.
export default function SignInMethods({ account, onChanged }: Props) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const identities = account.identities ?? [];
  const hasPassword = account.password !== false;
  const google = identities.some((identity) => identity.provider === "google");

  const act = async (work: () => Promise<unknown>) => {
    setBusy(true);
    setError("");
    try {
      await work();
      onChanged();
    } catch (failure) {
      setError(explain(failure));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="account-card">
      <h3>Sign-in</h3>
      <ul className="device-list">
        {hasPassword && (
          <li>
            <div>
              <strong>Email and password</strong>
              <span>{account.email}</span>
            </div>
          </li>
        )}
        {identities.map((identity) => (
          <li key={identity.id}>
            <div>
              <strong>{PROVIDERS[identity.provider] ?? identity.provider}</strong>
              <span>{identity.email ?? "No email shared"}</span>
            </div>
            {(hasPassword || identities.length > 1) && (
              <button
                type="button"
                className="btn btn-secondary btn-sm"
                disabled={busy}
                onClick={() => act(() => unlinkIdentity(identity.id))}
              >
                Unlink
              </button>
            )}
          </li>
        ))}
      </ul>
      {!google && (
        <>
          <p className="account-note">
            Link Google to sign in to this account with it, on this website and in the Sid apps. Your password keeps
            working.
          </p>
          <GoogleButton text="continue_with" onToken={(token, nonce) => act(() => linkGoogle(token, nonce))} />
        </>
      )}
      {error && (
        <p className="account-error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
