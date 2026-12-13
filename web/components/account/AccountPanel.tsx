"use client";

import { type FormEvent, useCallback, useEffect, useState } from "react";
import { explain } from "../../lib/account/api";
import { type AccountInfo, type Device, deleteAccount, overview, removeDevice, signOut } from "../../lib/account/flows";

const PLATFORMS: Record<string, string> = {
  macos: "Mac",
  ios: "iPhone or iPad",
  windows: "Windows",
  linux: "Linux",
  android: "Android",
  other: "Other",
};

const day = (seconds: number) =>
  new Date(seconds * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });

const size = (bytes: number) =>
  bytes < 1024 * 1024 ? `${Math.ceil(bytes / 1024)} KB` : `${(bytes / 1024 / 1024).toFixed(1)} MB`;

// A signed-in account: who it is, its devices, signing the website out, and deleting the account.
export default function AccountPanel({ onSignedOut }: { onSignedOut: () => void }) {
  const [account, setAccount] = useState<AccountInfo | null>(null);
  const [devices, setDevices] = useState<Device[]>([]);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [password, setPassword] = useState("");
  const [deleting, setDeleting] = useState(false);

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

  const erase = (event: FormEvent) => {
    event.preventDefault();
    act(async () => {
      await deleteAccount(password);
      setPassword("");
      onSignedOut();
    });
  };

  if (!account) {
    return <div className="account-card">{error ? <p className="account-error">{error}</p> : <p>Loading your account…</p>}</div>;
  }

  return (
    <div className="account-stack">
      <div className="account-card">
        <h2>{account.email}</h2>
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
        <p className="account-note">
          Next, open Sid on each device and sign in with this email and password in Settings &gt; Sid Account. Your
          bookmarks, history, reading list and open tabs then sync, encrypted on the device.
        </p>
      </div>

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

      <div className="account-card danger-zone">
        <h3>Delete account</h3>
        {!deleting ? (
          <>
            <p>Deletes the account and everything the service keeps for it, on every device. It cannot be undone.</p>
            <button type="button" className="btn btn-danger" onClick={() => setDeleting(true)}>
              Delete account…
            </button>
          </>
        ) : (
          <form className="account-form" onSubmit={erase}>
            <label className="field">
              <span>Your password, to confirm</span>
              <input
                type="password"
                autoComplete="current-password"
                required
                value={password}
                onChange={(e) => setPassword(e.target.value)}
              />
            </label>
            <div className="account-row">
              <button type="submit" className="btn btn-danger" disabled={busy}>
                {busy ? "Deleting…" : "Delete my account for good"}
              </button>
              <button type="button" className="btn btn-secondary" onClick={() => setDeleting(false)}>
                Cancel
              </button>
            </div>
          </form>
        )}
      </div>
    </div>
  );
}
