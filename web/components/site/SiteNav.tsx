"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useEffect, useState } from "react";
import { SECTIONS } from "../../lib/site";
import { SidMark } from "../SidMark";

export default function SiteNav() {
  const path = usePathname();
  const [open, setOpen] = useState(false);
  useEffect(() => setOpen(false), [path]);
  const current = (href: string) => (path.startsWith(href) ? "page" : undefined);

  return (
    <header className={open ? "nav open" : "nav"}>
      <nav className="nav-in" aria-label="Main">
        <Link className="brand" href="/">
          <SidMark width={28} />
          Sid
        </Link>
        <ul className="nav-links" id="nav-links">
          {SECTIONS.map((section) => (
            <li key={section.href}>
              <Link href={section.href} aria-current={current(section.href)}>
                {section.name}
              </Link>
            </li>
          ))}
        </ul>
        <div className="nav-end">
          <Link className="nav-sign" href="/account/" aria-current={current("/account/")}>
            Sign in
          </Link>
          <Link className="btn btn-solid btn-sm" href="/download/">
            Download
          </Link>
          <button type="button" className="chip menu-btn" aria-expanded={open} aria-controls="nav-links" onClick={() => setOpen((v) => !v)}>
            {open ? "Close" : "Menu"}
          </button>
        </div>
      </nav>
    </header>
  );
}
