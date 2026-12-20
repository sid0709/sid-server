import { changes, type Change } from "./changelog-data";

export type Day = {
  /** `2026-12-19`. */
  date: string;
  /** "December 19, 2026". */
  label: string;
  /** The versions the day's changes came in, as "1.147.3 – 1.152.1", or "" when none carried one. */
  range: string;
  changes: Change[];
};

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

/** "2026-12-19" as "December 19, 2026". Done by hand so that no time zone can move the day. */
export function formatDate(iso: string): string {
  const [year, month, day] = iso.split("-").map(Number);
  return `${MONTHS[month - 1]} ${day}, ${year}`;
}

/** Orders versions as numbers, not as text: 1.99.0 comes before 1.100.0. */
export function compareVersions(a: string, b: string): number {
  const left = a.split(".").map(Number);
  const right = b.split(".").map(Number);
  for (let i = 0; i < Math.max(left.length, right.length); i++) {
    const difference = (left[i] ?? 0) - (right[i] ?? 0);
    if (difference !== 0) return difference;
  }
  return 0;
}

function versionRange(list: Change[]): string {
  const versions = list.map((change) => change.version).filter(Boolean);
  if (versions.length === 0) return "";
  const sorted = [...versions].sort(compareVersions);
  const first = sorted[0];
  const last = sorted[sorted.length - 1];
  return first === last ? first : `${first} – ${last}`;
}

/** The changes by the day they were made, newest day first, each day in the order given (newest first). */
export function groupByDay(list: Change[] = changes): Day[] {
  const days = new Map<string, Change[]>();
  for (const change of list) {
    const day = days.get(change.date);
    if (day) day.push(change);
    else days.set(change.date, [change]);
  }
  return [...days.entries()]
    .sort(([a], [b]) => (a < b ? 1 : a > b ? -1 : 0))
    .map(([date, dayChanges]) => ({ date, label: formatDate(date), range: versionRange(dayChanges), changes: dayChanges }));
}

export const KIND_LABEL = { new: "New", fix: "Fix", faster: "Faster" } as const;

/** How many changes are of each kind. */
export function countKinds(list: Change[] = changes): Record<Change["kind"], number> {
  const counts = { new: 0, fix: 0, faster: 0 };
  for (const change of list) counts[change.kind] += 1;
  return counts;
}

/** The newest version any change carries. */
export function latestVersion(list: Change[] = changes): string {
  return list.map((change) => change.version).filter(Boolean).sort(compareVersions).pop() ?? "";
}
