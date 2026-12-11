// The command palette lives in the layout; anything on the page can open it with this event.

export const OPEN_PALETTE = "sid:open-palette";

export function openPalette() {
  window.dispatchEvent(new Event(OPEN_PALETTE));
}
