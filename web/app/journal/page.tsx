import type { Metadata } from "next";
import Link from "next/link";
import JsonLd from "../../components/site/JsonLd";
import PageHead from "../../components/site/PageHead";
import { formatDate } from "../../lib/changelog";
import { articles } from "../../lib/journal";
import { breadcrumbs, pageMeta } from "../../lib/seo";

export const metadata: Metadata = pageMeta({
  title: "Field notes: how the Sid agent browser works",
  description: "Articles on Sid, the AI agent browser: permission modes, privacy, the sid command, running on your own Claude or ChatGPT plan, and how it is benchmarked.",
  path: "/journal/",
});

export default function Page() {
  return (
    <main id="main-content">
      <PageHead title="Field notes" lead="How Sid works, what it does with your data, and how it is measured." />
      <section className="wrap end">
        <div>
          <ul className="notes">
            {articles().map((article) => (
              <li key={article.slug}>
                <Link href={`/journal/${article.slug}/`}>
                  <span className="small">
                    {article.category}
                    <br />
                    <time dateTime={article.date}>{formatDate(article.date)}</time>
                  </span>
                  <span>
                    <strong>{article.title}</strong>
                    <span className="dek">{article.dek}</span>
                  </span>
                </Link>
              </li>
            ))}
          </ul>
        </div>
      </section>
      <JsonLd data={breadcrumbs([["Field notes", "/journal/"]])} />
    </main>
  );
}
