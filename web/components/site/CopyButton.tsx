"use client";

import { useState } from "react";

export default function CopyButton({ value, className = "chip" }: { value: string; className?: string }) {
  const [said, setSaid] = useState("Copy");
  const copy = () => {
    const say = (word: string) => {
      setSaid(word);
      window.setTimeout(() => setSaid("Copy"), 1600);
    };
    navigator.clipboard?.writeText(value).then(
      () => say("Copied"),
      () => say("Select and copy"),
    );
  };
  return (
    <button type="button" className={className} onClick={copy}>
      {said}
    </button>
  );
}
