// The comparison, as of December 24, 2026, desktop versions with default settings. "none" means the browser has no
// agent for the row to apply to; "unknown" means no statement was found either way; † means no maker statement was
// found and the feature is absent from the pages read. Perplexity's pages could only be read as search summaries.
// Browsers change often: check again before editing a cell.

export type Mark = "yes" | "partly" | "no" | "none" | "unknown";
export type Cell = [Mark, string?] | string;
export type Row = { feature: string; cells: [Cell, Cell, Cell, Cell, Cell, Cell, Cell, Cell] };

export const CHECKED = "2026-12-24";
export const BROWSERS = ["Sid", "Google Chrome", "Safari", "Microsoft Edge", "Firefox", "Brave", "Dia", "Perplexity Comet"];
export const MARKS: Record<Mark, [string, string]> = { yes: ["✓", "Yes"], partly: ["◐", "Partly"], no: ["✕", "No"], none: ["–", "No agent"], unknown: ["?", "Not found"] };

const all5 = "Mac, Windows, Linux, iOS, Android";

export const GROUPS: { title: string; rows: Row[] }[] = [
  {
    title: "The agent",
    rows: [
      { feature: "Agent that clicks and types", cells: [["yes", "Your key or plan"], ["yes", "Paid AI plans; US, India"], ["no", "†"], ["partly", "Preview; US, Canada"], ["no", "Suggests entries, in beta"], ["partly", "Experimental; off by default"], ["yes", "Early preview, Mac"], ["yes", "Paid plan"]] },
      { feature: "Agent without a paid plan", cells: [["partly", "Free app; you pay the model"], ["no", "Needs AI plan"], ["none"], ["no", "Needs Premium or Pro"], ["none"], ["yes", "Per third-party reports"], ["partly", "Paid after a trial"], ["no", "Free not listed"]] },
      { feature: "Choose the model that drives it", cells: [["yes"], ["no", "Gemini only †"], ["none"], ["partly", "Model picker"], ["none"], ["yes", "Tool-capable models"], ["unknown"], ["partly", "Max plan only"]] },
      { feature: "Bring your own API key", cells: [["yes", "OpenRouter or OpenAI"], ["no", "†"], ["none"], ["no", "†"], ["partly", "Chat only, in beta"], ["partly", "Chat only"], ["unknown"], ["unknown"]] },
      { feature: "Asks before consequential actions", cells: [["yes", "Default setting"], ["yes"], ["none"], ["yes"], ["none"], ["partly", "When flagged as risky"], ["unknown"], ["yes"]] },
      { feature: "Scheduled agent tasks", cells: [["yes", "Routines"], ["partly", "Through Gemini app"], ["none"], ["partly", "Cowork schedules"], ["none"], ["no", "On the roadmap"], ["yes", "Through connected apps"], ["partly", "Browser steps attended"]] },
      { feature: "Remembers your preferences", cells: [["yes", "Memory Vault"], ["yes", "Gemini memory"], ["unknown"], ["yes"], ["yes", "Opt-in beta"], ["yes", "Opt-in"], ["no", "Removed Sep 2026"], ["yes", "Paid plan"]] },
    ],
  },
  {
    title: "Privacy",
    rows: [
      { feature: "Blocks ads and trackers by default", cells: [["yes"], ["partly", "Intrusive ads only"], ["partly", "Trackers, not ads"], ["partly", "Some trackers"], ["partly", "Trackers, not ads"], ["yes"], ["yes"], ["yes"]] },
      { feature: "Blocks third-party cookies by default", cells: [["yes"], ["no", "Incognito only"], ["yes"], ["partly", "Known trackers only"], ["yes"], ["yes"], ["unknown"], ["no", "Incognito only"]] },
      { feature: "End-to-end encrypted sync by default", cells: [["partly", "With a password; else one switch"], ["no", "Needs a passphrase"], ["partly", "Bookmarks need ADP"], ["no"], ["yes"], ["yes", "Sync is opt-in"], ["yes", "History not listed"], ["yes", "Passphrase; opt-in"]] },
      { feature: "Tor window", cells: [["yes", "Not Tor Browser"], ["no", "†"], ["no", "†"], ["no", "†"], ["no", "†"], ["yes", "Desktop"], ["no", "†"], ["no", "†"]] },
    ],
  },
  {
    title: "The browser",
    rows: [
      { feature: "Chrome Web Store extensions", cells: [["yes"], ["yes"], ["no", "Its own extensions †"], ["yes"], ["no", "Its own add-ons †"], ["yes"], ["yes"], ["yes"]] },
      { feature: "Vertical tabs", cells: [["yes"], ["yes", "Since April 2026"], ["yes", "macOS 27.3"], ["yes"], ["yes"], ["yes"], ["yes"], ["no", "†"]] },
      { feature: "Split view", cells: [["yes"], ["yes"], ["no", "†"], ["yes"], ["yes"], ["yes"], ["yes"], ["yes"]] },
      { feature: "Runs on", cells: ["Mac, Windows", all5, "Mac, iOS, iPadOS", all5, all5, all5, "Mac, Windows", "Mac, Windows, iOS, Android"] },
    ],
  },
];

export const SOURCES: [string, [string, string][]][] = [
  ["Chrome", [["auto browse", "https://support.google.com/chrome/answer/16821166"], ["sync passphrase", "https://support.google.com/chrome/answer/165139"], ["ad blocking", "https://support.google.com/chrome/answer/7632919"]]],
  ["Safari", [["overview", "https://www.apple.com/safari/"], ["iCloud security", "https://support.apple.com/en-us/102651"], ["macOS 27.3 window", "https://support.apple.com/guide/safari/customize-the-safari-window-ibrw1012/27.0/mac/27"]]],
  ["Edge", [["Browse with Copilot", "https://support.microsoft.com/en-us/edge/copilot/browse-with-copilot"], ["privacy", "https://learn.microsoft.com/en-us/legal/microsoft-edge/privacy"], ["tracking prevention", "https://learn.microsoft.com/en-us/microsoft-edge/web-platform/tracking-prevention"]]],
  ["Firefox", [["Smart Window", "https://www.firefox.com/en-US/smart-window/"], ["sync", "https://www.firefox.com/en-US/features/sync/"], ["cookie protection", "https://www.firefox.com/en-US/features/total-cookie-protection/"]]],
  ["Brave", [["AI browsing", "https://brave.com/blog/ai-browsing/"], ["Shields", "https://brave.com/shields/"], ["privacy", "https://brave.com/privacy/browser/"]]],
  ["Dia", [["changelog", "https://www.diabrowser.com/changelog"], ["plans", "https://www.diabrowser.com/plans"], ["security", "https://www.diabrowser.com/security"]]],
  ["Comet", [["assistant", "https://www.perplexity.ai/hub/blog/comet-assistant-puts-you-in-control"], ["sync", "https://www.perplexity.ai/help-center/comet/en/articles/12569908-sync-between-devices"], ["privacy", "https://www.perplexity.ai/help-center/comet/en/articles/12867356-browsing-privacy-safety"]]],
];
