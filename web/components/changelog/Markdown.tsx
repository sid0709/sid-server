import Markdown from "react-markdown";

// The markdown of a changelog entry (a release's summary, a change's body), drawn into plain HTML when the site is
// built. Only what sid's docs/changelog.md allows is drawn: paragraphs, lists, bold, italic, inline code and links.
// Anything else (a heading, an image, a table) loses its markup and keeps its words, and raw HTML is never drawn.
const ALLOWED = ["p", "ul", "ol", "li", "strong", "em", "code", "a", "br"];

export default function ChangelogMarkdown({ text, className }: { text: string; className?: string }) {
  return (
    <div className={className ? `cl-md ${className}` : "cl-md"}>
      <Markdown allowedElements={ALLOWED} unwrapDisallowed skipHtml>
        {text}
      </Markdown>
    </div>
  );
}
