// What the /account/ page does, step by step, in the order docs/protocol.md gives (sections 4 to 6). The keys are made
// by Sid's own code in the worker (keys.ts); this file only moves what that code hands it.

import { authed, forget, narrow, saved, send, type Session } from "./api";
import { authKey, type Kdf, login, loginProof, registration } from "./keys";

/** How the website names itself in the account's device list. */
export const DEVICE_NAME = "Sid website";

/** `invite`: sign-up needs an invite code (the server never says which). */
export type ServerInfo = {
  registration: "open" | "closed";
  invite?: boolean;
  email_verification: string;
  kdf: Kdf;
  providers?: string[];
};

export type Device = {
  id: string;
  name: string;
  platform: string;
  created_at: number;
  last_seen_at: number;
  current: boolean;
};

export type AccountInfo = {
  /** None for an account made with Google that gave no address. */
  email: string | null;
  created_at: number;
  verified: boolean;
  /** The password's key settings; none without a password. */
  kdf: Kdf | null;
  quota: { used: number; limit: number };
  /** Older servers leave these out: an account of theirs has a password and keys. */
  password?: boolean;
  keys?: boolean;
  identities?: { id: string; provider: string; email: string | null; created_at: number }[];
  deletion?: import("./provider").Deletion | null;
};

type Tokens = { access_token: string; access_expires_at: number; refresh_token: string };

export const serverInfo = () => send<ServerInfo>("GET", "/v1/info");

/** Makes the account, signs the website in for this tab, and gives the recovery key to show once. */
export async function signUp(email: string, password: string, invite?: string) {
  const info = await serverInfo();
  const made = await registration(email, password, info.kdf, DEVICE_NAME, invite);
  const answer = await send<{ device_id: string; session: Tokens; email_verification: string }>(
    "POST",
    "/v1/accounts",
    made.body,
  );
  const normalized = email.trim().toLowerCase();
  const session = await narrow(normalized, answer.device_id, answer.session);
  return { session, recoveryKey: made.recovery_key, emailVerification: answer.email_verification };
}

/** Signs the website in with the email and password, and proves its device key as the apps do. */
export async function signIn(email: string, password: string): Promise<Session> {
  const normalized = email.trim().toLowerCase();
  const { kdf } = await send<{ kdf: Kdf }>("POST", "/v1/accounts/prelogin", { email: normalized });
  const begun = await login(normalized, password, kdf, DEVICE_NAME);
  const answer = await send<{ device_id: string; session: Tokens; kdf: Kdf; wrapped_ak: string }>(
    "POST",
    "/v1/sessions",
    begun.body,
  );
  if (JSON.stringify(answer.kdf) !== JSON.stringify(kdf)) {
    throw new Error("The account's key settings changed during sign-in. Try again.");
  }
  const { key_proof } = await loginProof(normalized, answer.wrapped_ak, answer.device_id);
  await send("PATCH", `/v1/devices/${encodeURIComponent(answer.device_id)}`, { key_proof }, answer.session.access_token);
  return narrow(normalized, answer.device_id, answer.session);
}

export async function overview() {
  const [account, list] = await Promise.all([
    authed<AccountInfo>("GET", "/v1/account"),
    authed<{ devices: Device[] }>("GET", "/v1/devices"),
  ]);
  return { account, devices: list.devices };
}

export const removeDevice = (id: string) => authed<void>("DELETE", `/v1/devices/${encodeURIComponent(id)}`);

/** Signs the website out: its device leaves the account. The tab forgets the session even if the service is away. */
export async function signOut() {
  try {
    if (saved()) await authed<void>("DELETE", "/v1/sessions");
  } finally {
    forget();
  }
}

/** Deletes the account and everything the service holds for it, after the password proves it is the owner. */
export async function deleteAccount(password: string) {
  const session = saved();
  if (!session) throw new Error("Sign in again.");
  const account = await authed<AccountInfo>("GET", "/v1/account");
  if (!account.kdf) throw new Error("This account has no password: confirm with Google instead.");
  const { auth_key } = await authKey(session.email, password, account.kdf);
  await authed<void>("POST", "/v1/account/delete", { auth_key });
  forget();
}

export { saved };
