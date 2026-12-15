// Google's sign-in button on the account page (Google Identity Services, docs/federated-sign-in.md 4.1). Each try gets
// a fresh nonce from the account server, which Google copies into the ID token; the token goes to the account server
// at once, which checks it. The page keeps nothing of it.
//
// Google keeps one configuration per page, the last `initialize`'s: the page shows one Google button at a time.

import { send } from "./api";

/** Sid's web client (Google Cloud): a public value, the same one the account server's SID_OIDC_GOOGLE_CLIENT_IDS lists. */
export const GOOGLE_CLIENT_ID = "673092162433-7lrs9peglpfp95gkb0c8hmh94s4vcssi.apps.googleusercontent.com";

const SCRIPT = "https://accounts.google.com/gsi/client";
/** A nonce works for five minutes: the button takes a new one before then. */
const RENEW_MS = 4 * 60 * 1000;

type GoogleId = {
  initialize(options: Record<string, unknown>): void;
  renderButton(element: HTMLElement, options: Record<string, unknown>): void;
};

declare global {
  interface Window {
    google?: { accounts?: { id?: GoogleId } };
  }
}

let loading: Promise<GoogleId> | null = null;

function load(): Promise<GoogleId> {
  const ready = window.google?.accounts?.id;
  if (ready) return Promise.resolve(ready);
  loading ??= new Promise<GoogleId>((resolve, reject) => {
    const script = document.createElement("script");
    script.src = SCRIPT;
    script.async = true;
    script.onload = () => {
      const id = window.google?.accounts?.id;
      if (id) resolve(id);
      else reject(new Error("Google sign-in did not start."));
    };
    script.onerror = () => {
      loading = null;
      reject(new Error("Google sign-in could not load. Check the connection, or use an email and password."));
    };
    document.head.appendChild(script);
  });
  return loading;
}

export type ButtonText = "continue_with" | "signin_with";

/**
 * Puts Google's button into `element`. A press that ends in a Google sign-in calls `onToken` with the ID token and
 * the nonce it carries; the button then takes a new nonce for the next try. The function returned stops it.
 */
export async function mountGoogleButton(
  element: HTMLElement,
  text: ButtonText,
  onToken: (idToken: string, nonce: string) => void,
): Promise<() => void> {
  const fresh = () => send<{ nonce: string }>("POST", "/v1/auth/nonce").then((answer) => answer.nonce);
  // Google's script and the first nonce load side by side: each is a round trip, and the button needs both.
  const [google, first] = await Promise.all([load(), fresh()]);
  let stopped = false;
  let ready: string | null = first;
  const arm = async () => {
    const nonce = ready ?? (await fresh());
    ready = null;
    if (stopped) return;
    google.initialize({
      client_id: GOOGLE_CLIENT_ID,
      nonce,
      auto_select: false,
      ux_mode: "popup",
      callback: (answer: { credential?: string }) => {
        if (answer.credential) onToken(answer.credential, nonce);
        arm().catch(() => {});
      },
    });
    element.replaceChildren();
    google.renderButton(element, {
      type: "standard",
      theme: "outline",
      size: "large",
      shape: "pill",
      text,
      logo_alignment: "left",
      // Google draws the button 200 to 400 pixels wide.
      width: Math.max(200, Math.min(element.clientWidth || 320, 400)),
    });
  };
  await arm();
  const timer = window.setInterval(() => arm().catch(() => {}), RENEW_MS);
  return () => {
    stopped = true;
    window.clearInterval(timer);
  };
}
