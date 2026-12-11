import type { CSSProperties } from "react";

/** Custom properties in a style object, e.g. `vars({ "--d": 2 })`. Safe in server and client components. */
export function vars(values: Record<string, string | number>): CSSProperties {
  return values as CSSProperties;
}
