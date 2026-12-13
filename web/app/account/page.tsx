import type { Metadata } from "next";
import AccountApp from "../../components/account/AccountApp";
import LegalHeader from "../../components/legal/LegalHeader";
import Footer from "../../components/sections/Footer";

const title = "Sid account";
const description = "Create a Sid account for end-to-end encrypted sync between your devices, or manage the one you have.";

export const metadata: Metadata = {
  title: `${title} — Sid`,
  description,
  alternates: { canonical: "/account/" },
  openGraph: { title: `${title} — Sid`, description, url: "/account/", siteName: "Sid", type: "website" },
};

// /account/: create an account, sign in, keep the recovery key, see the devices, sign out, delete the account. The
// keys are made in the browser by Sid's own code (lib/account); the page explains what that means beside the form.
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
                <strong>Your password stays here.</strong> Sid&apos;s own key code runs in this page and turns the
                password into keys on your device. The service receives only a key that proves the password, never the
                password itself.
              </li>
              <li>
                <strong>The website only manages the account.</strong> Signed in here, it can list and remove devices
                and delete the account. It cannot read or change what you sync.
              </li>
              <li>
                <strong>Rather not use a web page?</strong> Create the account in the app instead: Settings &gt; Sid
                Account. A web page is code the server sends each time you open it, while the app&apos;s code is signed
                and installed once.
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
