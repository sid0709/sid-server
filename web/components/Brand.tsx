// The Sid name and its mark, as the headers show it. `href` is where it leads: the top of the home page from the home
// page itself, the home page from anywhere else.
export default function Brand({ href }: { href: string }) {
  return (
    <a className="brand" href={href} aria-label="Sid home">
      <span className="brand-mark" aria-hidden="true">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
          <rect x="4" y="4" width="11" height="11" rx="3" />
          <rect x="9" y="9" width="11" height="11" rx="3" />
        </svg>
      </span>
      <span>Sid</span>
    </a>
  );
}
