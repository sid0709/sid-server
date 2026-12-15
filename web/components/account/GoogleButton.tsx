"use client";

import { useEffect, useRef, useState } from "react";
import { type ButtonText, mountGoogleButton } from "../../lib/account/google";

type Props = {
  text?: ButtonText;
  /** The ID token of a finished Google sign-in and the nonce it carries. */
  onToken: (idToken: string, nonce: string) => void;
};

// Google's own button (it draws itself in a frame from accounts.google.com). Each press is a sign-in for a fresh nonce
// of the account server.
export default function GoogleButton({ text = "continue_with", onToken }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const latest = useRef(onToken);
  const [error, setError] = useState("");
  const [shown, setShown] = useState(false);

  useEffect(() => {
    latest.current = onToken;
  }, [onToken]);

  useEffect(() => {
    const element = box.current;
    if (!element) return;
    let stop: (() => void) | undefined;
    let gone = false;
    mountGoogleButton(element, text, (token, nonce) => latest.current(token, nonce))
      .then((stopper) => {
        if (gone) stopper();
        else {
          stop = stopper;
          setShown(true);
        }
      })
      .catch((failure: unknown) => setError(failure instanceof Error ? failure.message : String(failure)));
    return () => {
      gone = true;
      stop?.();
    };
  }, [text]);

  return (
    <div className="google-button">
      <div className="google-button-slot">
        {!shown && !error && (
          <div className="google-button-placeholder" aria-hidden="true">
            Loading Google sign-in…
          </div>
        )}
        <div ref={box} className="google-button-frame" />
      </div>
      {error && (
        <p className="account-error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
