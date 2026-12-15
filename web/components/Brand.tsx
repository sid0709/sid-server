import { SidMark } from "./SidMark";

// The Sid name and its mark, as the headers show it. `href` is where it leads: the top of the home page from the home
// page itself, the home page from anywhere else.
export default function Brand({ href }: { href: string }) {
  return (
    <a className="brand" href={href} aria-label="Sid home">
      <span className="brand-mark" aria-hidden="true">
        <SidMark width={20} />
      </span>
      <span>Sid</span>
    </a>
  );
}
