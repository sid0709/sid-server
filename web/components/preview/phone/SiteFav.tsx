import { SidMark } from "../icons";

// A site's tile on iPhone (Design/SidArt.swift `SiteFav`): a rounded square in hsl(hue 52% 40%) with the first letter
// in white, the hue worked out from the host exactly as the app does; with no host, the Sid mark on the wash color.

export function siteHue(text: string): number {
  let hash = 7;
  for (const char of text) hash = (hash * 31 + (char.codePointAt(0) ?? 0)) & 0x7fffffff;
  return hash % 360;
}

export function favLetter(text: string): string {
  const first = [...text].find((char) => /[\p{L}\p{N}]/u.test(char));
  return first ? first.toUpperCase() : "?";
}

type Props = { host: string; label?: string; size: number; radius: number; fontSize: number };

export default function SiteFav({ host, label, size, radius, fontSize }: Props) {
  if (!host) {
    return (
      <span className="pp-fav" style={{ width: size, height: size, borderRadius: radius, background: "var(--wash)", flex: "none" }}>
        <SidMark width={size * 0.55} color="var(--brand)" />
      </span>
    );
  }
  return (
    <span
      className="pp-fav"
      aria-hidden="true"
      style={{
        width: size,
        height: size,
        flex: "none",
        borderRadius: radius,
        background: `hsl(${siteHue(host)} 52% 40%)`,
        fontSize,
      }}
    >
      {favLetter(label || host)}
    </span>
  );
}
