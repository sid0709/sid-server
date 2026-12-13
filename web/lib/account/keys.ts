// The page's side of public/sid-account/worker.js: Sid's account key code, run in a worker so that key derivation does
// not freeze the page. Each request is one of the ops of crates/account-web in the Sid repository.

export type Kdf = { alg: string; m: number; t: number; p: number };

type Answer = { ok?: unknown; error?: string };

let worker: Worker | undefined;
let next = 0;
const waiting = new Map<number, (answer: Answer) => void>();

function start(): Worker {
  if (worker) return worker;
  worker = new Worker("/sid-account/worker.js");
  worker.onmessage = ({ data }: MessageEvent<{ id: number; answer: Answer }>) => {
    waiting.get(data.id)?.(data.answer);
    waiting.delete(data.id);
  };
  worker.onerror = () => {
    for (const settle of waiting.values()) settle({ error: "The key code stopped. Reload the page and try again." });
    waiting.clear();
    worker = undefined;
  };
  return worker;
}

function ask<T>(request: Record<string, unknown>): Promise<T> {
  const id = ++next;
  return new Promise<T>((resolve, reject) => {
    waiting.set(id, (answer) => (answer.error === undefined ? resolve(answer.ok as T) : reject(new Error(answer.error))));
    start().postMessage({ id, request });
  });
}

/** What `POST /v1/accounts` takes, and the recovery key to show once. */
export const registration = (email: string, password: string, kdf: Kdf, deviceName: string, invite?: string) =>
  ask<{ body: unknown; recovery_key: string }>({
    op: "register",
    email,
    password,
    kdf,
    device_name: deviceName,
    invite: invite || undefined,
  });

/** What `POST /v1/sessions` takes. The keys wait in the worker for `loginProof`. */
export const login = (email: string, password: string, kdf: Kdf, deviceName: string) =>
  ask<{ body: { device: { id: string } } }>({ op: "login", email, password, kdf, device_name: deviceName });

/** The device's key proof, from the sign-in's answer. */
export const loginProof = (email: string, wrappedAk: string, deviceId: string) =>
  ask<{ key_proof: string }>({ op: "login_proof", email, wrapped_ak: wrappedAk, device_id: deviceId });

/** The `auth_key` that deleting the account asks for. */
export const authKey = (email: string, password: string, kdf: Kdf) =>
  ask<{ auth_key: string }>({ op: "auth_key", email, password, kdf });
