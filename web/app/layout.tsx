import type { Metadata, Viewport } from "next";
import type { ReactNode } from "react";
// Fonts come from npm and are served from this site: visitors never contact a font service.
import "@fontsource-variable/bricolage-grotesque";
import "@fontsource-variable/instrument-sans";
import "@fontsource-variable/jetbrains-mono";
import "./globals.css";

const title = "Sid — Sid will make you another Sid...";
const description =
  "Sid is a fast, private, tabbed browser for Mac, Windows, Linux, iPhone and iPad with a built-in AI agent.";

export const metadata: Metadata = {
  metadataBase: new URL("https://browser.acornapply.com"),
  title,
  description,
  openGraph: { title, description, url: "https://browser.acornapply.com", siteName: "Sid", type: "website" },
  twitter: { card: "summary_large_image", title, description },
};

export const viewport: Viewport = {
  themeColor: "#06080d",
  colorScheme: "dark light",
};

// Runs before the first paint: marks that scripts work (so scroll reveals may hide things) and applies the theme the
// visitor chose earlier, which avoids a flash.
const bootScript = `(function(){var d=document.documentElement;d.classList.add("js");try{var t=localStorage.getItem("sid-theme");if(t==="light"||t==="dark")d.setAttribute("data-theme",t)}catch(e){}})();`;

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en" data-theme="dark" suppressHydrationWarning>
      <head>
        <script dangerouslySetInnerHTML={{ __html: bootScript }} />
      </head>
      <body>{children}</body>
    </html>
  );
}
