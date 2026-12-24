"use client";

import { useEffect } from "react";
import { mountMotion } from "./art/motion";

export default function Motion() {
  useEffect(() => {
    const root = document.querySelector<HTMLElement>("main.landing");
    if (root) return mountMotion(root);
  }, []);
  return null;
}
