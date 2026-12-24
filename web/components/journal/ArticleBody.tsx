// An article's Markdown, with three blocks of its own: ```poses (lines of `picture | title | text`), a quote that
// starts [!NOTE] (a callout), and code with a copy button. Raw HTML is never drawn.

import { isValidElement, type ReactNode } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import { headingId } from "../../lib/journal";
import CopyButton from "../site/CopyButton";

const textOf = (node: ReactNode): string =>
  typeof node === "string" || typeof node === "number"
    ? String(node)
    : Array.isArray(node)
      ? node.map(textOf).join("")
      : isValidElement<{ children?: ReactNode }>(node)
        ? textOf(node.props.children)
        : "";

const components: Components = {
  h2: ({ children }) => <h2 id={headingId(textOf(children))}>{children}</h2>,
  blockquote: ({ children }) => {
    const text = textOf(children).trim();
    return text.startsWith("[!NOTE]") ? <aside className="callout">{text.slice(7).trim()}</aside> : <blockquote>{children}</blockquote>;
  },
  pre: ({ children }) => {
    const code = isValidElement<{ className?: string; children?: ReactNode }>(children) ? children.props : {};
    const text = textOf(code.children).replace(/\n$/, "");
    if (code.className === "language-poses") {
      return (
        <ul className="poses">
          {text.split("\n").map((line) => {
            const [picture = "", title = "", body = ""] = line.split("|").map((part) => part.trim());
            return (
              <li key={title}>
                <img src={`/pet/${picture}.webp`} alt={`HutchPet: ${title}`} width={150} height={130} loading="lazy" />
                <strong>{title}.</strong> {body}
              </li>
            );
          })}
        </ul>
      );
    }
    return (
      <div className="code">
        <CopyButton value={text} className="copy" />
        <pre>
          <code>{text}</code>
        </pre>
      </div>
    );
  },
};

export default function ArticleBody({ markdown }: { markdown: string }) {
  return <ReactMarkdown components={components}>{markdown}</ReactMarkdown>;
}
