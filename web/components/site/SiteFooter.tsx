import Link from "next/link";
import { SidMark } from "../SidMark";
import SyncStatus from "./SyncStatus";

const columns: [string, [string, string][]][] = [
  ["Browser", [["/showcase/", "Showcase"], ["/#harness", "How it works"], ["/compare/", "Compare"], ["/benchmarks/", "Benchmarks"]]],
  ["Resources", [["/download/", "Downloads"], ["/journal/", "Journal"], ["/developers/", "Developers"], ["/changelog/", "Changelog"]]],
  ["Account", [["/account/", "Sign in"], ["/security/", "Security"], ["/privacy/", "Privacy policy"], ["/terms/", "Terms"]]],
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
            <p>Sid will make you another sid</p>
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
          <span>© {new Date().getFullYear()} Sid</span>
          <span className="foot-privacy">No analytics. No remote collection. Sites and brands in demos are made up.</span>
          <a href="mailto:sid@helpmesid.com">sid@helpmesid.com</a>
          <SyncStatus />
        </div>
      </div>
    </footer>
  );
}
