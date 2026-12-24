import type { MetadataRoute } from "next";
import benchmarks from "../content/benchmarks.json";
import downloads from "../content/downloads.json";
import { releases } from "../lib/changelog";
import { articles } from "../lib/journal";
import { SITE_URL } from "../lib/site";

export const dynamic = "force-static";

/** The day the site's own words last changed. Change it with them. */
const WRITTEN = "2026-12-24";

export default function sitemap(): MetadataRoute.Sitemap {
  const later = (a: string, b: string) => (a > b ? a : b);
  const pages: [string, string, number][] = [
    ["/", WRITTEN, 1],
    ["/download/", later(downloads.mac.date, downloads.windows.date), 0.9],
    ["/showcase/", WRITTEN, 0.8],
    ["/benchmarks/", benchmarks.generated, 0.8],
    ["/compare/", WRITTEN, 0.8],
    ["/security/", WRITTEN, 0.7],
    ["/developers/", WRITTEN, 0.6],
    ["/journal/", WRITTEN, 0.6],
    ["/changelog/", releases[0]?.date ?? WRITTEN, 0.5],
    ["/privacy/", WRITTEN, 0.3],
    ["/terms/", WRITTEN, 0.3],
  ];
  return [
    ...pages.map(([path, lastModified, priority]) => ({ url: `${SITE_URL}${path}`, lastModified, priority })),
    ...articles().map((a) => ({ url: `${SITE_URL}/journal/${a.slug}/`, lastModified: a.date, priority: 0.5 })),
  ];
}
