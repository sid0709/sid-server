"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useEffect, useState } from "react";
import { SECTIONS } from "../../lib/site";
import { SidMark } from "../SidMark";
import DownloadPicker from "../landing/DownloadPicker";
import Icon from "../landing/Icon";

export default function SiteNav() {
  const path = usePathname();
  const home = path === "/";
  const [open, setOpen] = useState(false);
  useEffect(() => setOpen(false), [path]);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (!(e.target instanceof Element) || !e.target.closest("header.nav")) setOpen(false);
    };
    const escape = (e: KeyboardEvent) => {
      if (e.key === "Escape") { setOpen(false); document.querySelector<HTMLButtonElement>("header.nav .menu-btn")?.focus(); }
    };
    document.addEventListener("click", close);
    document.addEventListener("keydown", escape);
    return () => { document.removeEventListener("click", close); document.removeEventListener("keydown", escape); };
  }, [open]);
  const hrefFor = (href: string) => home && ["/showcase/", "/benchmarks/", "/compare/"].includes(href) ? "#" + href.slice(1,-1) : href;
  const current = (href: string) => (path.startsWith(href) ? "page" : undefined);

  return (
    <header className={["nav", home && "landing-nav", open && "open"].filter(Boolean).join(" ")}>
      <nav className="nav-in" aria-label="Main">
        <Link className="brand" href={home ? "#home" : "/"} onClick={() => setOpen(false)}>
          <SidMark width={28} />
          Sid
        </Link>
        <ul className="nav-links" id="nav-links">
          {SECTIONS.map((section) => (
            <li key={section.href}>
              <Link href={hrefFor(section.href)} aria-current={current(section.href)} onClick={() => setOpen(false)}>
                {section.name}
              </Link>
            </li>
          ))}
        </ul>
        <div className="nav-end">
          <Link className="nav-sign" href="/account/" aria-current={current("/account/")}>
            Sign in
          </Link>
          {home ? <DownloadPicker onOpen={() => setOpen(false)}/> : <Link className="btn btn-solid btn-sm" href="/download/">Download</Link>}
          <button type="button" className="chip menu-btn" aria-label={open ? "Close navigation" : "Open navigation"} aria-expanded={open} aria-controls="nav-links" onClick={() => setOpen((v) => !v)}>
            {home ? <Icon name={open ? "close" : "menu"}/> : open ? "Close" : "Menu"}
          </button>
        </div>
      </nav>
    </header>
  );
}
