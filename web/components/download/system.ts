// Which system the visitor is on, from what the browser says about itself. Nothing is sent anywhere.

export type System = "mac" | "windows" | "linux" | "phone" | "other";

export function visitorSystem(agent: string = navigator.userAgent, touch: number = navigator.maxTouchPoints): System {
  if (/iPhone|iPad|iPod|Android/i.test(agent)) return "phone";
  // An iPad that asks for the desktop site says it is a Mac, and has fingers.
  if (/Mac OS X|Macintosh/i.test(agent)) return touch > 1 ? "phone" : "mac";
  if (/Windows/i.test(agent)) return "windows";
  if (/Linux|X11/i.test(agent)) return "linux";
  return "other";
}
