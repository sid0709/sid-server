// What the account page does with a Google sign-in (docs/federated-sign-in.md 4.1, 4.6, 4.7): sign the website in to
// the account that Google identity has, or make a keyless account for it, and delete with a fresh Google sign-in. The
// website never holds keys: its device is "web", its session may only manage the account.

import { authed, forget, keepSession, send } from "./api";
import { DEVICE_NAME } from "./flows";

type Tokens = { access_token: string; access_expires_at: number; refresh_token: string };

/** A deletion that waits: for a device of the account to confirm, or until `due_at`. */
export type Deletion = {
  status: "confirm" | "scheduled";
  requested_at: number;
  due_at: number | null;
  expires_at: number;
};

export type GoogleSignIn =
  | { kind: "account"; keys: boolean }
  | { kind: "none"; ticket: string; email: string | null };

function base64url(bytes: Uint8Array): string {
  let text = "";
  for (const byte of bytes) text += String.fromCharCode(byte);
  return btoa(text).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function random(length: number): string {
  return base64url(crypto.getRandomValues(new Uint8Array(length)));
}

/** The website as a device: a random id and a key it never uses, since it never receives the account key. */
function webDevice() {
  return { id: random(16), name: DEVICE_NAME, platform: "web", public_key: random(32) };
}

const proof = (idToken: string, nonce: string) => ({ provider: "google", id_token: idToken, nonce });

/** Signs the website in with Google: to the account this identity has, or an offer to make one. */
export async function signInWithGoogle(idToken: string, nonce: string): Promise<GoogleSignIn> {
  const answer = await send<{
    status: "account" | "none";
    signup?: string;
    email?: string | null;
    device_id?: string;
    keys?: boolean;
    session?: Tokens;
  }>("POST", "/v1/auth/provider", { ...proof(idToken, nonce), device: webDevice() });
  if (answer.status === "none" && answer.signup) {
    return { kind: "none", ticket: answer.signup, email: answer.email ?? null };
  }
  if (!answer.session || !answer.device_id) throw new Error("The account service answered something unexpected.");
  keepSession(answer.email ?? "", answer.device_id, answer.session);
  return { kind: "account", keys: Boolean(answer.keys) };
}

/** Makes a keyless account for the Google identity of `ticket`: the first app device that signs in makes its keys. */
export async function signUpWithGoogle(ticket: string, email: string | null, invite: string) {
  const answer = await send<{ device_id: string; session: Tokens }>("POST", "/v1/accounts", {
    identity: { ticket },
    device: webDevice(),
    invite: invite.trim() || undefined,
  });
  keepSession(email ?? "", answer.device_id, answer.session);
}

/**
 * Deletes the account with a fresh Google sign-in. The website holds no key, so the service waits: for a device of the
 * account to confirm, or 72 hours when it has none. Null when the account is gone at once (it never is from here
 * today, but the service decides).
 */
export async function deleteWithGoogle(idToken: string, nonce: string): Promise<Deletion | null> {
  const answer = await authed<Deletion | undefined>("POST", "/v1/account/delete", { identity: proof(idToken, nonce) });
  if (!answer) {
    forget();
    return null;
  }
  return answer;
}

export const cancelDeletion = () => authed<void>("POST", "/v1/account/deletion/cancel", {});

/** Links the Google account of a fresh sign-in, so that it signs in to this account from now on. */
export const linkGoogle = (idToken: string, nonce: string) =>
  authed<unknown>("POST", "/v1/account/identities", proof(idToken, nonce));

/** Unlinks a sign-in provider. The service refuses to take an account's last way in. */
export const unlinkIdentity = (id: string) =>
  authed<void>("DELETE", `/v1/account/identities/${encodeURIComponent(id)}`);
