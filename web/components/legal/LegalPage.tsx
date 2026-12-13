import type { ReactNode } from "react";
import Footer from "../sections/Footer";
import LegalHeader from "./LegalHeader";

type Props = {
  title: string;
  lead: ReactNode;
  /** The day the text last changed: `iso` for the machine, `text` for people. */
  updated: { iso: string; text: string };
  /** The page's sections in order, as [id, title]; the list beside the text links to them. */
  toc: [string, string][];
  children: ReactNode;
};

// The frame of a policy page (privacy, terms): its title block, a list of its sections (beside the text on wide
// screens, above it on narrow ones), the text, and the site's footer.
export default function LegalPage({ title, lead, updated, toc, children }: Props) {
  return (
    <>
      <a className="skip-link" href="#main-content">
        Skip to content
      </a>
      <LegalHeader />
      <main id="main-content" className="legal">
        <div className="container">
          <div className="legal-head">
            <p className="eyebrow">Legal</p>
            <h1>{title}</h1>
            <p className="legal-meta">
              Last updated <time dateTime={updated.iso}>{updated.text}</time>
            </p>
            <p className="section-lead">{lead}</p>
          </div>
          <div className="legal-layout">
            <nav className="legal-toc" aria-label="On this page">
              <p>On this page</p>
              <ol>
                {toc.map(([id, label]) => (
                  <li key={id}>
                    <a href={`#${id}`}>{label}</a>
                  </li>
                ))}
              </ol>
            </nav>
            <article className="legal-body">{children}</article>
          </div>
        </div>
      </main>
      <Footer />
    </>
  );
}

// One part of a policy page and the target of its entry in the list; the stylesheet numbers both alike.
export function Part({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  return (
    <section id={id} aria-labelledby={`${id}-title`}>
      <h2 id={`${id}-title`}>{title}</h2>
      {children}
    </section>
  );
}
