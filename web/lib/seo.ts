// Search and share metadata, built the same way for every page.

import type { Metadata } from "next";
import { SITE_NAME, SITE_URL } from "./site";

type Page = {
  /** The page's own title; the site name is added by the root layout's template. */
  title: string;
  description: string;
  /** The path, with its trailing slash. */
  path: string;
  image?: string;
  type?: "website" | "article";
  published?: string;
};

export function pageMeta({ title, description, path, image = "/og/home.png", type = "website", published }: Page): Metadata {
  return {
    title,
    description,
    alternates: { canonical: path },
    openGraph: {
      title: `${title} | ${SITE_NAME}`,
      description,
      url: path,
      siteName: SITE_NAME,
      type,
      images: [{ url: image, width: 1200, height: 630 }],
      ...(published ? { publishedTime: published } : {}),
    },
    twitter: { card: "summary_large_image", title: `${title} | ${SITE_NAME}`, description, images: [image] },
  };
}

export const organization = {
  "@type": "Organization",
  name: SITE_NAME,
  url: SITE_URL,
  logo: `${SITE_URL}/apple-icon.png`,
  email: "sid@helpmesid.com",
};

export const breadcrumbs = (trail: [string, string][]) => ({
  "@context": "https://schema.org",
  "@type": "BreadcrumbList",
  itemListElement: [["Sid", "/"] as [string, string], ...trail].map(([name, path], i) => ({
    "@type": "ListItem",
    position: i + 1,
    name,
    item: `${SITE_URL}${path}`,
  })),
});

export function application(version: { mac: string; windows: string }) {
  return {
    "@context": "https://schema.org",
    "@type": "SoftwareApplication",
    name: "Sid",
    applicationCategory: "BrowserApplication",
    description: "A web browser with a built-in AI agent that clicks, types and fills forms while you watch.",
    operatingSystem: "macOS 13 or later, Windows 10 or later",
    softwareVersion: version.mac,
    downloadUrl: `${SITE_URL}/download/`,
    offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
    publisher: organization,
  };
}
