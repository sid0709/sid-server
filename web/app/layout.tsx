import type { Metadata, Viewport } from "next";
import type { ReactNode } from "react";
// Fonts come from npm and are served from this site: visitors never contact a font service.
import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/inter/700.css";
import JsonLd from "../components/site/JsonLd";
import SiteFooter from "../components/site/SiteFooter";
import SiteNav from "../components/site/SiteNav";
import { organization } from "../lib/seo";
import { SITE_NAME, SITE_URL } from "../lib/site";
import "./globals.css";

const description =
  "Sid is a free web browser with a built-in AI agent for Mac and Windows. It clicks, types and fills forms while you watch, and asks before anything that is yours to decide.";

export const metadata: Metadata = {
  metadataBase: new URL(SITE_URL),
  title: { default: "Sid: AI agent browser for Mac and Windows", template: "%s | Sid" },
  description,
  applicationName: SITE_NAME,
  openGraph: { siteName: SITE_NAME, type: "website", locale: "en_US", images: [{ url: "/og/home.png", width: 1200, height: 630 }] },
  twitter: { card: "summary_large_image" },
  robots: { index: true, follow: true, googleBot: { index: true, follow: true, "max-image-preview": "large", "max-snippet": -1 } },
};

export const viewport: Viewport = { themeColor: "#ffffff" };

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en">
      <body>
        <a className="skip-link" href="#main-content">
          Skip to content
        </a>
        <SiteNav />
        {children}
        <SiteFooter />
        <JsonLd data={{ "@context": "https://schema.org", "@graph": [organization, { "@type": "WebSite", name: SITE_NAME, url: SITE_URL }] }} />
      </body>
    </html>
  );
}
