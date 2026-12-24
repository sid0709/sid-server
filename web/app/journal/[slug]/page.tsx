import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import ArticleBody from "../../../components/journal/ArticleBody";
import Toc from "../../../components/journal/Toc";
import JsonLd from "../../../components/site/JsonLd";
import { formatDate } from "../../../lib/changelog";
import { article, articles } from "../../../lib/journal";
import { breadcrumbs, organization, pageMeta } from "../../../lib/seo";
import { SITE_URL } from "../../../lib/site";

type Props = { params: Promise<{ slug: string }> };

export const dynamicParams = false;

export function generateStaticParams() {
  return articles().map(({ slug }) => ({ slug }));
}

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const found = article((await params).slug);
  if (!found) return {};
  return pageMeta({
    title: found.title,
    description: found.dek,
    path: `/journal/${found.slug}/`,
    image: `/og/${found.slug}.png`,
    type: "article",
    published: found.date,
  });
}

export default async function Page({ params }: Props) {
  const found = article((await params).slug);
  if (!found) notFound();
  const more = articles()
    .filter((a) => a.slug !== found.slug)
    .sort((a, b) => Number(b.category === found.category) - Number(a.category === found.category))
    .slice(0, 3);

  return (
    <main id="main-content">
      <article className="article">
        <header className="wrap" style={{ maxWidth: 1008 }}>
          <p className="small">
            <Link href="/journal/">Field notes</Link> / {found.category}
          </p>
          <h1>{found.title}</h1>
          <p className="lead">{found.dek}</p>
          <p className="small">
            The Sid team, <time dateTime={found.date}>{formatDate(found.date)}</time>, {found.minutes} min read
          </p>
        </header>
        <div className="wrap reader" style={{ maxWidth: 1008 }}>
          <div className="body">
            <ArticleBody markdown={found.body} />
          </div>
          <Toc headings={found.headings} />
        </div>
      </article>
      <section className="wrap end" style={{ maxWidth: 1008 }}>
        <div>
          <h2 style={{ marginBottom: 16 }}>Read next</h2>
          <ul className="notes">
            {more.map((a) => (
              <li key={a.slug}>
                <Link href={`/journal/${a.slug}/`}>
                  <span className="small">{a.category}</span>
                  <span>
                    <strong>{a.title}</strong>
                    <span className="dek">{a.dek}</span>
                  </span>
                </Link>
              </li>
            ))}
          </ul>
        </div>
      </section>
      <JsonLd
        data={{
          "@context": "https://schema.org",
          "@type": "Article",
          headline: found.title,
          description: found.dek,
          datePublished: found.date,
          dateModified: found.date,
          image: `${SITE_URL}/og/${found.slug}.png`,
          author: organization,
          publisher: organization,
          mainEntityOfPage: `${SITE_URL}/journal/${found.slug}/`,
        }}
      />
      <JsonLd data={breadcrumbs([["Field notes", "/journal/"], [found.title, `/journal/${found.slug}/`]])} />
    </main>
  );
}
