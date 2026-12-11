import { useSyncExternalStore } from "react";

// The page is dark first. The visitor's choice is kept on their own device (localStorage), nowhere else.

export type Theme = "dark" | "light";

const EVENT = "sid:theme";
const KEY = "sid-theme";

export function readTheme(): Theme {
  return document.documentElement.getAttribute("data-theme") === "light" ? "light" : "dark";
}

export function applyTheme(theme: Theme) {
  document.documentElement.setAttribute("data-theme", theme);
  try {
    localStorage.setItem(KEY, theme);
  } catch {
    // Storage can be blocked; the choice then lasts for the visit only.
  }
  window.dispatchEvent(new Event(EVENT));
}

export function toggleTheme() {
  applyTheme(readTheme() === "dark" ? "light" : "dark");
}

function subscribe(onChange: () => void) {
  window.addEventListener(EVENT, onChange);
  return () => window.removeEventListener(EVENT, onChange);
}

export function useTheme(): Theme {
  return useSyncExternalStore(subscribe, readTheme, () => "dark");
}
