"use client";

// The article's contents, with the part being read marked.

import { useEffect, useState } from "react";

export default function Toc({ headings }: { headings: { id: string; text: string }[] }) {
  const [active, setActive] = useState(headings[0]?.id);

  useEffect(() => {
    const read = () => {
      const past = headings.filter(({ id }) => (document.getElementById(id)?.getBoundingClientRect().top ?? Infinity) < window.innerHeight * 0.35);
      setActive(past.at(-1)?.id ?? headings[0]?.id);
    };
    read();
    window.addEventListener("scroll", read, { passive: true });
    return () => window.removeEventListener("scroll", read);
  }, [headings]);

  return (
    <nav className="toc" aria-label="On this page">
      <strong>On this page</strong>
      {headings.map(({ id, text }) => (
        <a key={id} href={`#${id}`} className={id === active ? "on" : undefined}>
          {text}
        </a>
      ))}
    </nav>
  );
}
