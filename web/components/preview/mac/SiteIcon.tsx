import { hostOf, START } from "../demo";
import { MacIcon } from "../icons";

// A site's glyph in the Mac app (icons/chrome.rs `site_icon`): the logo the app ships for a few sites, a letter tile for a
// few more, else a globe. The sample sites of the preview stand in for real favicons with letter tiles of their own.

const LOGOS: Record<string, [dark: string, light: string]> = {
  "github.com": ["github.svg", "github-light.svg"],
  "youtube.com": ["youtube.svg", "youtube.svg"],
  "youtu.be": ["youtube.svg", "youtube.svg"],
  "figma.com": ["figma.svg", "figma.svg"],
  "linear.app": ["linear.svg", "linear.svg"],
};

const LETTERS: Record<string, [label: string, fill: string, color: string]> = {
  "wikipedia.org": ["W", "#ffffff", "#111111"],
  "en.wikipedia.org": ["W", "#ffffff", "#111111"],
  "news.ycombinator.com": ["Y", "#ff6600", "#ffffff"],
  "developer.mozilla.org": ["M", "#1b1b22", "#8cb4ff"],
  "coffee.example": ["C", "#6e4426", "#fbf6ef"],
  "shop.example": ["S", "#14181f", "#ffffff"],
  "travel.example": ["T", "#0b6e99", "#ffffff"],
};

export default function SiteIcon({ address, size, dark }: { address: string; size: number; dark: boolean }) {
  if (address === START) return <MacIcon name="globe" size={size} color="var(--muted)" />;
  const host = hostOf(address);
  const logo = LOGOS[host];
  if (logo) {
    // eslint-disable-next-line @next/next/no-img-element
    return <img src={`/preview/${logo[dark ? 0 : 1]}`} width={size} height={size} alt="" style={{ flex: "none" }} />;
  }
  const letter = LETTERS[host];
  if (!letter) return <MacIcon name="globe" size={size} color="var(--muted)" />;
  const [label, fill, color] = letter;
  return (
    <span
      aria-hidden="true"
      style={{
        width: size,
        height: size,
        flex: "none",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        borderRadius: Math.round(size * 0.28),
        background: fill,
        color,
        fontSize: Math.round(size * 0.66),
        lineHeight: `${size}px`,
        fontWeight: 700,
        fontFamily: label === "W" ? "Georgia, serif" : undefined,
      }}
    >
      {label}
    </span>
  );
}
