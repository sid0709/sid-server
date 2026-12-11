import { useEffect, useState } from "react";

// This page is served by the same host as the sync service (nginx sends /v1/ and /healthz to it), so the page can ask
// the service about itself. Anywhere else (a local preview) the request fails and the page says so quietly.

export const FALLBACK_COLLECTIONS = [
  "bookmarks",
  "history",
  "passwords",
  "autofill",
  "settings",
  "tabs",
  "extensions",
  "reading_list",
  "collections",
  "annotations",
];

export type SyncInfo = {
  state: "checking" | "online" | "unreachable";
  collections: string[];
};

let request: Promise<string[] | null> | undefined;

function load(): Promise<string[] | null> {
  request ??= fetch("/v1/info", { cache: "no-store", signal: AbortSignal.timeout(6000) })
    .then((response) => (response.ok ? response.json() : Promise.reject(new Error(String(response.status)))))
    .then((body: { collections?: unknown }) =>
      Array.isArray(body.collections) ? body.collections.filter((c): c is string => typeof c === "string") : [],
    )
    .catch(() => null);
  return request;
}

export function useSyncInfo(): SyncInfo {
  const [info, setInfo] = useState<SyncInfo>({ state: "checking", collections: FALLBACK_COLLECTIONS });

  useEffect(() => {
    let cancelled = false;
    load().then((collections) => {
      if (cancelled) return;
      setInfo(
        collections === null
          ? { state: "unreachable", collections: FALLBACK_COLLECTIONS }
          : { state: "online", collections: collections.length ? collections : FALLBACK_COLLECTIONS },
      );
    });
    return () => {
      cancelled = true;
    };
  }, []);

  return info;
}

export function collectionLabel(name: string): string {
  const text = name.replace(/_/g, " ");
  return text.charAt(0).toUpperCase() + text.slice(1);
}
