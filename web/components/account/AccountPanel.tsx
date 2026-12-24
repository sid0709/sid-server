"use client";

import { useCallback, useEffect, useState } from "react";
import { explain } from "../../lib/account/api";
import { type AccountInfo, type Device, overview, removeDevice, signOut } from "../../lib/account/flows";
import DeletionCard from "./DeletionCard";
import SignInMethods from "./SignInMethods";

const PLATFORMS: Record<string, string> = {
  macos: "Mac",
  ios: "iPhone or iPad",
  windows: "Windows",
  linux: "Linux",
  android: "Android",
  web: "Website",
  other: "Other",
};

const day = (seconds: number) =>
  new Date(seconds * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });

const size = (bytes: number) =>
  bytes < 1024 * 1024 ? `${Math.ceil(bytes / 1024)} KB` : `${(bytes / 1024 / 1024).toFixed(1)} MB`;

// A signed-in account: who it is, its devices, how it signs in, signing the website out, and deleting the account.
export default function AccountPanel({ onSignedOut }: { onSignedOut: () => void }) {
  const [account, setAccount] = useState<AccountInfo | null>(null);
  const [devices, setDevices] = useState<Device[]>([]);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const load = useCallback(() => {
    overview()
      .then(({ account, devices }) => {
        setAccount(account);
        setDevices(devices);
      })
      .catch((failure) => {
        setError(explain(failure));
        if (failure?.status === 401) onSignedOut();
      });
  }, [onSignedOut]);

  useEffect(load, [load]);

  const act = async (work: () => Promise<void>) => {
    setBusy(true);
    setError("");
    try {
      await work();
    } catch (failure) {
      setError(explain(failure));
    } finally {
      setBusy(false);
    }
  };

  const remove = (device: Device) => act(async () => {
    await removeDevice(device.id);
    setDevices((list) => list.filter((item) => item.id !== device.id));
  });

  const leave = () => act(async () => {
    await signOut();
    onSignedOut();
  });

  if (!account) {
    return <div className="account-card">{error ? <p className="account-error">{error}</p> : <p>Loading your account…</p>}</div>;
  }

  return (
    <div className="account-stack">
      <div className="account-card">
        <h2>{account.email ?? "Your Sid account"}</h2>
        <dl className="account-facts">
          <div>
            <dt>Member since</dt>
            <dd>{day(account.created_at)}</dd>
          </div>
          <div>
            <dt>Encrypted data stored</dt>
            <dd>
              {size(account.quota.used)} of {size(account.quota.limit)}
            </dd>
          </div>
        </dl>
        {account.keys === false ? (
          <p className="account-callout">
            <strong>Finish on your Mac or iPhone.</strong> The account has no keys yet, so nothing syncs. Open Sid, go
            to Settings &gt; Sid Account and choose Continue with Google: that device makes the account&apos;s keys and
            shows a recovery key to keep.
          </p>
        ) : account.password === false ? (
          <p className="account-note">
            On each device, open Sid and choose Continue with Google in Settings &gt; Sid Account. With end-to-end
            encryption on, a new device waits until you approve it on one you already use, matching a 6-digit code, or
            enter your recovery key. Your bookmarks, history, reading list and open tabs then sync, encrypted on the
            device.
          </p>
        ) : (
          <p className="account-note">
            Sid signs in with Google now: link Google below, then open Sid on each device and choose Continue with
            Google in Settings &gt; Sid Account. Your bookmarks, history, reading list and open tabs then sync,
            encrypted on the device.
          </p>
        )}
      </div>

      <SignInMethods account={account} onChanged={load} />

      <div className="account-card">
        <h3>Devices</h3>
        <ul className="device-list">
          {devices.map((device) => (
            <li key={device.id}>
              <div>
                <strong>{device.name}</strong>
                {device.current && <span className="device-badge">This website</span>}
                <span>
                  {PLATFORMS[device.platform] ?? device.platform} · last used {day(device.last_seen_at)}
                </span>
              </div>
              {!device.current && (
                <button type="button" className="btn btn-secondary btn-sm" disabled={busy} onClick={() => remove(device)}>
                  Remove
                </button>
              )}
            </li>
          ))}
        </ul>
        <button type="button" className="btn btn-secondary" disabled={busy} onClick={leave}>
          Sign out of this website
        </button>
      </div>

      {error && (
        <p className="account-error" role="alert">
          {error}
        </p>
      )}

      <DeletionCard account={account} onGone={onSignedOut} onChanged={load} />
    </div>
  );
}
