// The pictures shown when a link to the site is shared, drawn when the site is built: one for the site and one for
// each field note.

import { ImageResponse } from "next/og";
import { SID_MARK_PATH, SID_MARK_VIEWBOX } from "../../../components/sid-mark";
import { article, articles } from "../../../lib/journal";

export const dynamic = "force-static";
export const dynamicParams = false;

export function generateStaticParams() {
  return [{ file: "home.png" }, ...articles().map((a) => ({ file: `${a.slug}.png` }))];
}

export async function GET(_: Request, { params }: { params: Promise<{ file: string }> }) {
  const { file } = await params;
  const found = article(file.replace(/\.png$/, ""));
  return new ImageResponse(
    (
      <div style={{ width: "100%", height: "100%", display: "flex", flexDirection: "column", justifyContent: "space-between", padding: 80, background: "#ffffff", color: "#111111" }}>
        <div style={{ display: "flex", alignItems: "center", gap: 20, fontSize: 40, fontWeight: 700 }}>
          <svg width="64" height="64" viewBox={SID_MARK_VIEWBOX}>
            <path d={SID_MARK_PATH} fill="#111111" fillRule="evenodd" />
          </svg>
          Sid
        </div>
        <div style={{ display: "flex", fontSize: found ? 64 : 76, lineHeight: 1.12, letterSpacing: -2, maxWidth: 1000 }}>
          {found ? found.title : "A browser with an agent built in"}
        </div>
        <div style={{ display: "flex", justifyContent: "space-between", fontSize: 28, color: "#666666" }}>
          <span>{found ? found.category : "Free for Mac and Windows"}</span>
          <span>helpmesid.com</span>
        </div>
      </div>
    ),
    { width: 1200, height: 630 },
  );
}
