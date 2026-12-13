import type { Metadata } from "next";
import AccountApp from "../../components/account/AccountApp";
import LegalHeader from "../../components/legal/LegalHeader";
import Footer from "../../components/sections/Footer";

const title = "Sid account";
const description =
  "Continue with Google for end-to-end encrypted sync between your devices: Google says who you are, your Sid apps keep the keys.";

export const metadata: Metadata = {
  title: `${title} — Sid`,
  description,
  alternates: { canonical: "/account/" },
  openGraph: { title: `${title} — Sid`, description, url: "/account/", siteName: "Sid", type: "website" },
  // Google's sign-in checks the page's origin from the Referer header, which the site's no-referrer policy drops; here
  // requests carry the origin alone (never the path), and only over HTTPS.
  referrer: "strict-origin",
};

// /account/: continue with Google (or an email and password), see the devices and sign-in methods, sign out, delete
// the account. With Google the website holds no keys; with a password Sid's own code makes them in the browser
// (lib/account). The page explains what that means beside the form.
export default function AccountPage() {
  return (
    <>
      <a className="skip-link" href="#main-content">
        Skip to content
      </a>
      <LegalHeader />
      <main id="main-content" className="account">
        <div className="container account-layout">
          <div className="account-intro">
            <p className="eyebrow">Sid account</p>
            <h1>
              One account, <span className="grad">every device.</span>
            </h1>
            <p className="section-lead">
              A Sid account syncs your bookmarks, history, reading list and open tabs between Sid on your Mac and your
              iPhone, end-to-end encrypted: the service stores data it cannot read.
            </p>
            <ul className="account-points">
              <li>
                <strong>Google says who you are; Sid keeps the keys.</strong> The keys that encrypt your sync are made
                and kept by Sid on your Mac or iPhone, never by Google, this website or the service.
              </li>
              <li>
                <strong>A new device needs one you already have.</strong> Signing in on a new device, you approve it on
                one you already use by matching a 6-digit code, or enter your recovery key. A Google sign-in alone
                opens nothing.
              </li>
              <li>
                <strong>The website only manages the account.</strong> Signed in here, it can list and remove devices,
                link Google, and delete the account. It cannot read or change what you sync.
              </li>
              <li>
                <strong>Rather use a password?</strong> Sid&apos;s own key code then runs in this page and turns the
                password into keys on your device; the service never receives the password. Or create the account in
                the app: Settings &gt; Sid Account.
              </li>
            </ul>
          </div>
          <AccountApp />
        </div>
      </main>
      <Footer />
    </>
  );
}
