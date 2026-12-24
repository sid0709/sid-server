import type { ReactNode } from "react";

const paths: Record<string, ReactNode> = {
  apple: <path fill="currentColor" stroke="none" d="M17.4 1c.2 1.5-.6 3.1-1.5 4.1-1 1.1-2.4 1.9-3.8 1.8-.2-1.5.5-3 1.6-4.1.9-1 2.5-1.8 3.7-1.8M21 17c-.4 1.2-.9 2.3-1.7 3.4-1 1.4-2 2.8-3.6 2.8-1.3 0-1.9-.8-3.6-.8-1.6 0-2.3.8-3.7-.8-1.5 0-2.5-1.3-3.5-2.7C2.4 17 1.3 11.1 4 8.4c1.2-1.2 2.7-1.8 4.2-1.8 1.6 0 2.9 1 3.9 1 1 0 2.7-1.2 4.6-1 1.5.1 3.1.6 4.2 2.2-3.6 2.1-3.5 6.8.1 8.2Z"/>,
  win: <path fill="currentColor" stroke="none" d="M2 2h9.3v9.3H2zm10.7 0H22v9.3h-9.3ZM2 12.7h9.3V22H2Zm10.7 0H22V22h-9.3Z"/>,
  play: <path strokeWidth="2.2" d="M6.4 4.6a.7.7 0 0 1 1-.6l12.3 7.4a.7.7 0 0 1 0 1.2L7.4 20a.7.7 0 0 1-1-.6Z" fill="currentColor"/>,
  pause: <path strokeWidth="4" d="M8 5v14M16 5v14"/>,
  chev: <path d="m6 9 6 6 6-6"/>,
  menu: <path d="M3 8h18M3 16h18"/>,
  close: <path d="m6 6 12 12M6 18 18 6"/>,
  eye: <><path d="M2 12s3-7 10-7 10 7 10 7-3 7-10 7S2 12 2 12Z"/><circle cx="12" cy="12" r="3"/></>,
  layers: <path d="m2 7 10-5 10 5-10 5Z M2 12l10 5 10-5M2 17l10 5 10-5"/>,
  shield: <path d="m12 2 8 3v6c0 4-3 8-8 11-5-3-8-7-8-11V5Z M8.5 11.5l2.5 2.6 4.5-5"/>,
  lock: <><rect x="4" y="10" width="16" height="12" rx="3"/><path d="M7 10V7a5 5 0 0 1 10 0v3m-5 5v2"/></>,
  settings: <><path d="M3 7h3m6 0h9M3 17h9m6 0h3"/><circle cx="9" cy="7" r="3"/><circle cx="15" cy="17" r="3"/></>,
  tabs: <><rect x="2" y="3" width="20" height="18" rx="4"/><path d="M2 9h20m-13 0v12M6 6h.1"/></>,
  cursor: <><path d="m6 4 13 9.1-6 .8-2.6 5.5Z" fill="none"/><path d="M13 3v2m4 1 2-2M4 12H2"/></>,
};

export default function Icon({ name }: { name: keyof typeof paths }) {
  return <svg className="ic" viewBox="0 0 24 24" aria-hidden="true">{paths[name]}</svg>;
}
