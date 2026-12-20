import published from "../content/changelog.json";

// Sid's changelog, newest release first. deploy/release/publish-mac.sh writes content/changelog.json with each release
// of Sid for the Mac, from the changelog.json people write in the sid repository (sid's docs/changelog.md is the guide)
// with each release's date added. It is read when the site is built: a file without this shape stops the build, so the
// live page keeps the last good changelog rather than showing part of a bad one. The page draws what the file holds,
// in its order.

export type Kind = "new" | "improved" | "fix";

export type Change = {
  kind: Kind;
  /** Where in Sid, such as "tabs". Plain text. */
  area?: string;
  /** One line of plain text. */
  title: string;
  /** Markdown: paragraphs, lists, bold, italic, inline code, https links (components/changelog/Markdown.tsx). */
  body?: string;
};

export type Release = {
  /** "2.0.0". */
  version: string;
  /** "2026-12-21": the day the release was tagged. */
  date: string;
  /** Markdown, a sentence or two about the release as a whole. */
  summary?: string;
  /** As written: the most important first. */
  changes: Change[];
};

export const KINDS: readonly Kind[] = ["new", "improved", "fix"];
export const KIND_LABEL: Record<Kind, string> = { new: "New", improved: "Improved", fix: "Fix" };

const VERSION = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;
const DATE = /^\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])$/;

function fail(where: string, what: string): never {
  throw new Error(`content/changelog.json: ${where} ${what}. deploy/release/check_changelog.py checks the same shape.`);
}

function record(value: unknown, where: string): Record<string, unknown> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) fail(where, "must be an object");
  return value as Record<string, unknown>;
}

function known(value: Record<string, unknown>, keys: readonly string[], where: string) {
  for (const key of Object.keys(value)) if (!keys.includes(key)) fail(where, `has an unknown field "${key}"`);
}

function text(value: unknown, where: string, required: boolean): string | undefined {
  if (value === undefined && !required) return undefined;
  if (typeof value !== "string" || !value.trim()) fail(where, "must be a non-empty string");
  return value;
}

function readChange(value: unknown, where: string): Change {
  const change = record(value, where);
  known(change, ["kind", "area", "title", "body"], where);
  if (!KINDS.includes(change.kind as Kind)) fail(`${where}.kind`, `must be one of ${KINDS.join(", ")}`);
  return {
    kind: change.kind as Kind,
    area: text(change.area, `${where}.area`, false),
    title: text(change.title, `${where}.title`, true) as string,
    body: text(change.body, `${where}.body`, false),
  };
}

function readRelease(value: unknown, where: string): Release {
  const release = record(value, where);
  known(release, ["version", "date", "summary", "changes"], where);
  if (typeof release.version !== "string" || !VERSION.test(release.version)) fail(`${where}.version`, "must look like 2.0.0");
  if (typeof release.date !== "string" || !DATE.test(release.date)) fail(`${where}.date`, "must look like 2026-12-21");
  if (!Array.isArray(release.changes) || release.changes.length === 0) fail(`${where}.changes`, "must list at least one change");
  return {
    version: release.version,
    date: release.date,
    summary: text(release.summary, `${where}.summary`, false),
    changes: release.changes.map((change, index) => readChange(change, `${where}.changes[${index}]`)),
  };
}

/** Orders versions as numbers, not as text: 2.9.0 comes before 2.10.0. */
export function compareVersions(a: string, b: string): number {
  const left = a.split(".").map(Number);
  const right = b.split(".").map(Number);
  for (let i = 0; i < Math.max(left.length, right.length); i++) {
    const difference = (left[i] ?? 0) - (right[i] ?? 0);
    if (difference !== 0) return difference;
  }
  return 0;
}

/** The releases of a published changelog, checked: newest first, each version once. */
export function readChangelog(data: unknown): Release[] {
  const file = record(data, "the file");
  known(file, ["releases"], "the file");
  if (!Array.isArray(file.releases)) fail("releases", "must be a list");
  const list = file.releases.map((release, index) => readRelease(release, `releases[${index}]`));
  list.forEach((release, index) => {
    if (index > 0 && compareVersions(list[index - 1].version, release.version) <= 0) {
      fail(`releases[${index}]`, `(${release.version}) must be older than the release before it, newest first`);
    }
  });
  return list;
}

export const releases: Release[] = readChangelog(published);

const MONTHS = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
];

/** "2026-12-21" as "December 21, 2026". Done by hand so that no time zone can move the day. */
export function formatDate(iso: string): string {
  const [year, month, day] = iso.split("-").map(Number);
  return `${MONTHS[month - 1]} ${day}, ${year}`;
}

/** How many changes of each kind the releases hold. */
export function countKinds(list: Release[] = releases): Record<Kind, number> {
  const counts: Record<Kind, number> = { new: 0, improved: 0, fix: 0 };
  for (const release of list) for (const change of release.changes) counts[change.kind] += 1;
  return counts;
}

/** How many changes the releases hold. */
export function changeCount(list: Release[] = releases): number {
  return list.reduce((total, release) => total + release.changes.length, 0);
}

/** The words of a markdown text without its markup, for a short excerpt where markdown is not drawn. */
export function plainText(markdown: string): string {
  return markdown
    .replace(/<[^>]*>/g, "")
    .replace(/^\s{0,3}#{1,6}\s+/gm, "")
    .replace(/`([^`]*)`/g, "$1")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/(\*\*|__)(.+?)\1/g, "$2")
    .replace(/(^|[\s(])[*_](\S(?:.*?\S)?)[*_](?=[\s).,;:!?]|$)/g, "$1$2")
    .replace(/^\s*(?:[-*+]|\d+\.)\s+/gm, "")
    .replace(/\s+/g, " ")
    .trim();
}

/** At most `limit` characters of a markdown text's words, cut at a word with an ellipsis. */
export function excerpt(markdown: string, limit = 230): string {
  const words = plainText(markdown);
  return words.length > limit ? `${words.slice(0, limit - 1).replace(/\s+\S*$/, "")}…` : words;
}
