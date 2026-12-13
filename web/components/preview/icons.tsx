import type { CSSProperties } from "react";
import { AGENT_ICONS } from "./data/agent-icons";
import { MAC_ICONS } from "./data/mac-icons";
import { PHONE_ICONS } from "./data/phone-icons";
import { SID_MARK_PATH } from "./data/sid-mark";

// The glyphs of the live previews, drawn from the apps' own icon tables (scripts/preview-assets.mjs copies them).

/** An icon of the Mac app: its artwork on a 24 × 24 grid, stroked or filled in the color of the text, as GPUI draws it. */
export function MacIcon({ name, size, color, style }: { name: string; size: number; color?: string; style?: CSSProperties }) {
  const [stroke, artwork] = MAC_ICONS[name] ?? MAC_ICONS.globe;
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={stroke}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      style={{ flex: "none", color, ...style }}
      dangerouslySetInnerHTML={{ __html: artwork }}
    />
  );
}

/** An icon of the Full Agent (crates/agent-home `sf_icon`): its artwork on a 24 × 24 grid, stroked 1.8 wide by default. */
export function AgentIcon({ name, size, color, stroke = 1.8 }: { name: string; size: number; color?: string; stroke?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={stroke}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      style={{ flex: "none", color }}
      dangerouslySetInnerHTML={{ __html: AGENT_ICONS[name] ?? AGENT_ICONS.spark }}
    />
  );
}

/** An icon of the iPhone app (SidIcon): its paths stroked 1.8 wide on a 24 × 24 grid, or filled. */
export function PhoneIcon({ name, size = 24, color, stroke = 1.8 }: { name: string; size?: number; color?: string; stroke?: number }) {
  const spec = PHONE_ICONS[name] ?? PHONE_ICONS.x;
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true" style={{ flex: "none", color }}>
      {spec.paths.map((d, index) =>
        spec.fill ? (
          <path key={index} d={d} fill="currentColor" />
        ) : (
          <path
            key={index}
            d={d}
            fill="none"
            stroke="currentColor"
            strokeWidth={spec.widths?.[index] ?? stroke}
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        ),
      )}
    </svg>
  );
}

/** The Sid mark, `width` wide and in proportion (82.56 × 100). */
export function SidMark({ width, color, style }: { width: number; color: string; style?: CSSProperties }) {
  return (
    <svg
      width={width}
      height={(width * 100) / 82.56}
      viewBox="0 0 82.56 100"
      aria-hidden="true"
      style={{ flex: "none", ...style }}
    >
      <path d={SID_MARK_PATH} fill={color} />
    </svg>
  );
}

/** The mark's glow on the start page (sid-glow.svg): the same shape, blurred, on a grid 32 units larger on each side. */
export function SidGlow({ color, style }: { color: string; style?: CSSProperties }) {
  return (
    <svg viewBox="-32 -32 146.56 164" aria-hidden="true" style={style}>
      <defs>
        <filter id="sid-preview-glow" x="-40%" y="-40%" width="180%" height="180%">
          <feGaussianBlur stdDeviation="13" />
        </filter>
      </defs>
      <path d={SID_MARK_PATH} fill={color} filter="url(#sid-preview-glow)" />
    </svg>
  );
}
