// The field notes: one Markdown file each in content/journal/, read when the site is built. Adding a file adds the
// article, its page, its contents list and its place in the sitemap. Front matter is `key: value` lines.

import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";

export type Article = {
  slug: string;
  title: string;
  dek: string;
  category: string;
  order: number;
  /** "2026-12-24". */
  date: string;
  body: string;
  minutes: number;
  headings: { id: string; text: string }[];
};

const folder = path.join(process.cwd(), "content", "journal");

export const headingId = (text: string) =>
  text
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");

function parse(file: string): Article {
  const text = readFileSync(path.join(folder, file), "utf8").replace(/\r\n/g, "\n");
  const match = /^---\n([\s\S]*?)\n---\n([\s\S]*)$/.exec(text);
  if (!match) throw new Error(`content/journal/${file}: no front matter`);
  const [, head = "", body = ""] = match;
  const fields = new Map(head.split("\n").map((line) => [line.slice(0, line.indexOf(":")).trim(), line.slice(line.indexOf(":") + 1).trim()]));
  const need = (key: string) => {
    const value = fields.get(key);
    if (!value) throw new Error(`content/journal/${file}: ${key} is missing`);
    return value;
  };
  const headings = [...body.matchAll(/^## (.+)$/gm)].map((m) => ({ id: headingId(m[1]!), text: m[1]! }));
  return {
    slug: file.replace(/\.md$/, ""),
    title: need("title"),
    dek: need("dek"),
    category: need("category"),
    order: Number(need("order")),
    date: need("date"),
    body,
    minutes: Math.max(1, Math.round(body.split(/\s+/).length / 200)),
    headings,
  };
}

export function articles(): Article[] {
  return readdirSync(folder)
    .filter((file) => file.endsWith(".md"))
    .map(parse)
    .sort((a, b) => a.order - b.order);
}

export const article = (slug: string) => articles().find((a) => a.slug === slug);
