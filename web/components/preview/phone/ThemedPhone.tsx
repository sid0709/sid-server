"use client";

import { useTheme } from "../../../lib/theme";
import FitToWidth from "../../FitToWidth";
import PhoneBrowser, { type PhoneView } from "./PhoneBrowser";

/** Sid for iPhone (426 × 898 with its frame) scaled to the width it is given, in the theme the page is in. */
export default function ThemedPhone({ active, view }: { active?: number; view?: PhoneView }) {
  const dark = useTheme() === "dark";
  return (
    <FitToWidth width={426} height={898}>
      <PhoneBrowser dark={dark} active={active} view={view} />
    </FitToWidth>
  );
}
