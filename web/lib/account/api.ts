// Calls to the account service under /v1/ (same host: nginx hands /v1/ to sid-server), and the session this tab holds.
//
// A session made here is narrowed at once to the `account` scope (docs/protocol.md, section 5): the website manages the
// account and its devices and can never read or write synced data. It lives in this tab's sessionStorage, so closing
// the tab forgets it; "Sign out" also removes the website's device from the account.

export type Session = {
  email: string;
  deviceId: string;
  access: string;
  accessExpiresAt: number;
  refresh: string;
};

type Tokens = { access_token: string; access_expires_at: number; refresh_token: string };

export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
    readonly retryAfter?: number,
  ) {
    super(message);
  }
}

const KEY = "sid-account-session";

export async function send<T>(method: string, path: string, body?: unknown, token?: string): Promise<T> {
  const headers: Record<string, string> = { Accept: "application/json" };
  if (body !== undefined) headers["Content-Type"] = "application/json";
  if (token) headers.Authorization = `Bearer ${token}`;
  let response: Response;
  try {
    response = await fetch(path, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
      cache: "no-store",
    });
  } catch {
    throw new ApiError(0, "network", "The account service did not answer. Check the connection and try again.");
  }
  if (response.status === 204) return undefined as T;
  const answer = await response.json().catch(() => null);
  if (!response.ok) {
    const error = answer?.error ?? {};
    const retry = Number(response.headers.get("Retry-After") ?? error.retry_after) || undefined;
    throw new ApiError(response.status, error.code ?? "unknown", error.message ?? `HTTP ${response.status}`, retry);
  }
  return answer as T;
}

export function saved(): Session | null {
  try {
    const text = sessionStorage.getItem(KEY);
    return text ? (JSON.parse(text) as Session) : null;
  } catch {
    return null;
  }
}

export function forget() {
  sessionStorage.removeItem(KEY);
}

/** Keeps a session for this tab: one already narrowed, or a provider sign-in's, which is the `account` scope alone. */
export function keepSession(email: string, deviceId: string, tokens: Tokens): Session {
  return keep(email, deviceId, tokens);
}

function keep(email: string, deviceId: string, tokens: Tokens): Session {
  const session = {
    email,
    deviceId,
    access: tokens.access_token,
    accessExpiresAt: tokens.access_expires_at,
    refresh: tokens.refresh_token,
  };
  sessionStorage.setItem(KEY, JSON.stringify(session));
  return session;
}

/** Trades a fresh sign-in's tokens for ones that may only manage the account, and keeps them for this tab. */
export async function narrow(email: string, deviceId: string, tokens: Tokens): Promise<Session> {
  const answer = await send<{ session: Tokens }>("POST", "/v1/sessions/refresh", {
    refresh_token: tokens.refresh_token,
    scopes: ["account"],
  });
  return keep(email, deviceId, answer.session);
}

async function refreshed(session: Session): Promise<Session> {
  try {
    const answer = await send<{ session: Tokens }>("POST", "/v1/sessions/refresh", { refresh_token: session.refresh });
    return keep(session.email, session.deviceId, answer.session);
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) forget();
    throw error;
  }
}

/** A call with this tab's session, renewing the access token when it is about to run out (15 minutes). */
export async function authed<T>(method: string, path: string, body?: unknown): Promise<T> {
  let session = saved();
  if (!session) throw new ApiError(401, "signed_out", "Sign in again.");
  if (session.accessExpiresAt - Date.now() / 1000 < 60) session = await refreshed(session);
  try {
    return await send<T>(method, path, body, session.access);
  } catch (error) {
    if (!(error instanceof ApiError) || error.code !== "unauthorized") throw error;
    session = await refreshed(session);
    return send<T>(method, path, body, session.access);
  }
}

/** What a person should read for an error the service gave. */
export function explain(error: unknown): string {
  if (!(error instanceof ApiError)) return error instanceof Error ? error.message : String(error);
  const wait = error.retryAfter ? ` Try again in ${Math.ceil(error.retryAfter / 60)} min.` : " Try again later.";
  switch (error.code) {
    case "email_taken":
      return "That email already has a Sid account. Sign in with its email and password, then link Google to it here.";
    case "invalid_identity":
      return "Google's sign-in was not accepted. Try again.";
    case "invalid_ticket":
      return "That took too long. Continue with Google again.";
    case "identity_taken":
      return "That Google account belongs to another Sid account.";
    case "last_sign_in":
      return "That is the account's only way to sign in, so it stays.";
    case "registration_closed":
      return "Sign-up is closed on this server, or the invite code is wrong.";
    case "invalid_credentials":
      return "The email or the password is wrong.";
    case "locked":
      return `Too many wrong passwords for this email.${wait}`;
    case "rate_limited":
      return `Too many tries.${wait}`;
    case "device_limit":
      return "The account has the most devices it may have (50). Remove one in the Sid app first.";
    case "bad_request":
      return "The service did not accept that. Check the email address.";
    default:
      return error.message;
  }
}
