import Link from "next/link";
import { SidMark } from "../SidMark";
import SyncStatus from "./SyncStatus";

const columns: [string, [string, string][]][] = [
  ["Product", [["/download/", "Download"], ["/showcase/", "Showcase"], ["/benchmarks/", "Benchmarks"], ["/compare/", "Compare"]]],
  ["Resources", [["/journal/", "Field notes"], ["/developers/", "Developers"], ["/changelog/", "Changelog"], ["/security/", "Privacy and sync"]]],
  ["Account", [["/account/", "Sign in"], ["/privacy/", "Privacy policy"], ["/terms/", "Terms"]]],
];

export default function SiteFooter() {
  return (
    <footer className="foot">
      <div className="wrap">
        <div className="foot-in">
          <div className="foot-brand">
            <Link className="brand" href="/">
              <SidMark width={26} />
              Sid
            </Link>
            <p>A web browser with an agent built in, for macOS and Windows.</p>
          </div>
          {columns.map(([title, links]) => (
            <nav key={title} aria-label={title}>
              <strong>{title}</strong>
              {links.map(([href, name]) => (
                <Link key={href} href={href}>
                  {name}
                </Link>
              ))}
            </nav>
          ))}
        </div>
        <div className="foot-note">
          <span>No analytics. No remote collection. Sites and brands in demos are made up.</span>
          <a href="mailto:sid@helpmesid.com">sid@helpmesid.com</a>
          <SyncStatus />
        </div>
      </div>
    </footer>
  );
}
