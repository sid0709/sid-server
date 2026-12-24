import Link from "next/link";

export default function NotFound() {
  return (
    <main id="main-content" className="not-found">
      <h1>Page not found</h1>
      <p className="lead">There is nothing at this address.</p>
      <Link className="btn btn-solid" href="/">
        Back to Sid
      </Link>
    </main>
  );
}
