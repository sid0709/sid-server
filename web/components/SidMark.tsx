import type { CSSProperties } from "react";
import { SID_MARK_PATH, SID_MARK_VIEWBOX } from "./preview/data/sid-mark";

export function SidMark({ width, color = "currentColor", style }: { width: number; color?: string; style?: CSSProperties }) {
  return (
    <svg width={width} height={width} viewBox={SID_MARK_VIEWBOX} aria-hidden="true" style={{ flex: "none", ...style }}>
      <path d={SID_MARK_PATH} fill={color} fillRule="evenodd" />
    </svg>
  );
}
