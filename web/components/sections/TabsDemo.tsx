"use client";

import { useState } from "react";

const layouts = {
  vertical: { label: "Vertical rail", preview: "[Pinned] [Group: Research · 4] · Split View active" },
  top: { label: "Top tabs", preview: "Tab 1 | Tab 2 | [Work Group ▾] · Hover preview on" },
} as const;

type Layout = keyof typeof layouts;

export default function TabsDemo() {
  const [layout, setLayout] = useState<Layout>("vertical");

  return (
    <div className="vignette">
      <div className="seg-toggle" role="group" aria-label="Tab layout demo">
        {(Object.keys(layouts) as Layout[]).map((key) => (
          <button
            key={key}
            type="button"
            className={layout === key ? "active" : undefined}
            aria-pressed={layout === key}
            onClick={() => setLayout(key)}
          >
            {layouts[key].label}
          </button>
        ))}
      </div>

      <div className="tabs-mock" data-layout={layout} aria-hidden="true">
        <div className="tabs-mock-strip">
          <span className="chip pinned">
            <svg width="10" height="10" viewBox="0 0 24 24" fill="currentColor">
              <path d="M14 3 21 10l-3 1-4 4v5l-2 2-3-6-5-1 2-2h5l4-4 1-3Z" />
            </svg>
            Mail
          </span>
          <span className="chip group">
            <i></i>Research · 4
          </span>
          <span className="chip current">Spec</span>
          <span className="chip">Split ▥</span>
        </div>
        <div className="tabs-mock-page">
          <span className="skeleton w60"></span>
          <span className="skeleton w90"></span>
          <span className="skeleton w75"></span>
        </div>
      </div>

      <div className="mono-line">{layouts[layout].preview}</div>
    </div>
  );
}
