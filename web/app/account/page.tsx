import type { Metadata } from "next";
import AccountApp from "../../components/account/AccountApp";
import { SidMark } from "../../components/SidMark";
import { pageMeta } from "../../lib/seo";

const title = "Sign in";
const description =
  "Continue with Google for end-to-end encrypted sync between your devices: Google says who you are, your Sid apps keep the keys.";

export const metadata: Metadata = {
  ...pageMeta({ title, description, path: "/account/" }),
  // A sign-in page is nothing to find by searching.
  robots: { index: false, follow: true },
  // Google's sign-in checks the page's origin from the Referer header, which the site's no-referrer policy drops; here
  // requests carry the origin alone (never the path), and only over HTTPS.
  referrer: "strict-origin",
};

// /account/: continue with Google, see the devices and sign-in methods, sign out, delete the account. The website
// holds no keys: they are made and kept by the Sid apps.
export default function AccountPage() {
  return (
    <>
      {/* Start reaching Google while the page loads: its script and button frame come from accounts.google.com. */}
      <link rel="preconnect" href="https://accounts.google.com" />
      <link rel="preload" as="script" href="https://accounts.google.com/gsi/client" />
      <main id="main-content" className="signin">
        <AccountApp
          intro={
            <header>
              <SidMark width={56} />
              <h1>Sign in to Sid</h1>
              <p>Sync bookmarks, history, passwords and tabs between your devices. Sid works without an account.</p>
            </header>
          }
          note={<p className="signin-note">Google says who you are. Your Sid apps keep the keys, so this website never sees your synced data.</p>}
        />
      </main>
    </>
  );
}
