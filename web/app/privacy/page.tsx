import type { Metadata } from "next";
import { pageMeta } from "../../lib/seo";
import LegalPage, { Part } from "../../components/legal/LegalPage";

const title = "Privacy policy";
const description = "What Sid, Sid accounts and this website keep about you, and what they cannot see.";

export const metadata: Metadata = pageMeta({ title, description, path: "/privacy/" });

// The parts in page order; the list beside the text is made from them.
const parts = {
  basics: "Using Sid without an account",
  services: "Services Sid contacts for you",
  account: "Sid accounts",
  use: "How we use information",
  keeping: "Keeping and deleting",
  google: "Google user data",
  website: "This website",
  security: "Security",
  children: "Children",
  rights: "Your rights",
  changes: "Changes to this policy",
  contact: "Contact",
};

// Who receives what when a feature reaches beyond the page you are on: [feature, service, what it receives].
const services = [
  [
    "Search and suggestions",
    "The search engine you choose, such as Google, DuckDuckGo, Bing or Kagi",
    "Your searches, and what you type in the address bar while search suggestions are on.",
  ],
  [
    "Blocking ads, trackers and harmful sites",
    "Public list hosts, such as EasyList and uBlock Origin",
    "Requests for the lists. Sid checks addresses against them on your device.",
  ],
  [
    "Google Web Risk (optional, Mac)",
    "Google",
    "Only if you add your own Web Risk key: list updates, and short hash prefixes of an address that matches the list on your device. Never the address itself.",
  ],
  [
    "AI assistant (Mac)",
    "The AI provider you connect with your own key: OpenRouter or OpenAI",
    "Your request and the parts of your pages it needs to answer, which can include a picture of the page.",
  ],
  ["Translation (Mac)", "Google Translate", "The text of a page you ask Sid to translate."],
  [
    "Password breach check (Mac)",
    "Have I Been Pwned (api.pwnedpasswords.com)",
    "When you ask for a check: the first five characters of each password's SHA-1 hash. Never a password.",
  ],
  [
    "Secure DNS (Mac)",
    "The provider you pick: Cloudflare, Google or Quad9",
    "The names of the sites you visit. By default Sid uses your system's DNS instead.",
  ],
  ["Tor windows (Mac)", "The Tor network", "Your traffic in Tor windows, relayed so that sites do not see your address."],
  ["Extensions (Mac)", "Chrome Web Store (Google)", "Requests to install and update the extensions you add."],
  ["Updates (Mac)", "GitHub", "Checks for, and downloads of, new versions of Sid."],
  [
    "Notifications for received tabs (iPhone, iPad)",
    "Apple Push Notification service",
    "A notice that a tab arrived, without its address or title (see part 3).",
  ],
  ["Gmail and Google Calendar (optional, Mac)", "Google", "See part 6."],
];

export default function PrivacyPage() {
  return (
    <LegalPage
      title={title}
      lead={
        <>
          This policy covers Sid for Mac, Sid for iPhone and iPad, the optional Sid account service and this website,
          helpmesid.com. “We” means the team that makes Sid, whom you can reach at{" "}
          <a href="mailto:sid@helpmesid.com">sid@helpmesid.com</a>.
        </>
      }
      updated={{ iso: "2026-12-24", text: "24 December 2026" }}
      toc={Object.entries(parts)}
    >
      <div className="legal-summary">
        <h2>The short version</h2>
        <ul>
          <li>Sid works without an account. Without one, nothing about you or what you browse is sent to us.</li>
          <li>With a Sid account, what you sync is encrypted on your device before it is sent. With end-to-end encryption on, or an email and password, we cannot read it. With Google, Apple or Microsoft and end-to-end encryption off, we keep a sealed copy of your key so that a new device needs only your sign-in, so we could technically read it.</li>
          <li>No ads, no trackers, no analytics. We do not sell data or share it for marketing.</li>
          <li>
            You can delete your account in the app at any time, and the server erases it at once. A deletion asked for on
            the website with Google alone waits for one of your devices to confirm it, or 72 hours.
          </li>
        </ul>
      </div>

      <Part id="basics" title={parts.basics}>
        <p>
          Sid is a web browser. The pages you open, the searches you make and the files you download go straight from
          your device to those sites, under their own privacy policies.
        </p>
        <p>
          Your history, bookmarks, open tabs, saved passwords, settings and everything else Sid remembers are stored on
          your device. Without a Sid account, none of it is sent to us. Sid has no analytics, no usage statistics and no
          advertising or tracking code, and it sends us no crash reports.
        </p>
      </Part>

      <Part id="services" title={parts.services}>
        <p>
          Some features need a service other than the site you are on. Sid contacts that service straight from your
          device, only when you use the feature. We do not receive what is sent, and the service&apos;s own privacy
          policy applies.
        </p>
        <div className="legal-table">
          <table>
            <thead>
              <tr>
                <th scope="col">Feature</th>
                <th scope="col">Service</th>
                <th scope="col">What it receives</th>
              </tr>
            </thead>
            <tbody>
              {services.map(([feature, service, receives]) => (
                <tr key={feature}>
                  <td>{feature}</td>
                  <td>{service}</td>
                  <td>{receives}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <p>
          On iPhone and iPad, Sid&apos;s AI answers are made on the device, and pages are translated by Apple&apos;s
          Translation framework.
        </p>
        <p>
          Sid can also work with services we do not run today, such as email aliases, an IP-protection relay and crash
          reports. If we start running one, this policy will say what it keeps before the feature is offered.
        </p>
      </Part>

      <Part id="account" title={parts.account}>
        <p>
          A Sid account is optional. It lets your devices sync and send tabs to each other. You can create one in the
          Sid app or on this website&apos;s account page (<a href="/account/">/account/</a>), with Google or with an
          email and password; either way the keys that protect your data are made on your device. Our account service runs on our server at
          helpmesid.com; if you point Sid at another account server, whoever runs that server holds your
          account instead of us.
        </p>
        <h3>What the server keeps</h3>
        <ul>
          <li>
            <strong>Your email address</strong>, which names your account (with Google, the address Google gives). We use it to sign you in and, when needed, to
            write to you about your account. Never for marketing.
          </li>
          <li>
            <strong>Sign-in data.</strong> Your password never leaves your device. The server keeps a salted hash of a
            key derived from it, your account key encrypted with your password and with your recovery key, and a hash of
            each session token. A session ends after 90 days without use. An account made with Google has no password:
            the server keeps its account key encrypted with the recovery key, and a check value that lets your devices
            confirm they hold the right key without revealing it. While end-to-end encryption is off, it also keeps a
            copy of the account key, sealed with a secret that is not stored with your data, to give to a new device
            that signs in. Turning end-to-end encryption on deletes that copy.
          </li>
          <li>
            <strong>If you sign in with Google:</strong> a one-way hash of your Google account&apos;s identifier, the
            email address Google gives and when you linked it. Not the token Google signs, nor your name or picture,
            which the token also carries. While end-to-end encryption is off, a device that signs in with Google gets the
            copy of your account key from us. With it on, it gets no keys from us: one of your devices approves it after
            you match a 6-digit code on both, or you enter your recovery key. The request to join, sealed keys
            included, is answered within 10 minutes and erased within a day.
          </li>
          <li>
            <strong>If you sign in with Apple (iPhone and iPad):</strong> the same as with Google: a one-way hash of
            the identifier Apple gives Sid for you, the email address Apple gives (which may be a private relay
            address that forwards to yours) and when you linked it. And one thing more: Apple&apos;s refresh token for
            Sid, kept only so that we can tell Apple to revoke it when you delete the account or unlink Apple, as Apple
            asks. It gives no way into your Sid account and no access to what you sync.
          </li>
          <li>
            <strong>If you sign in with Microsoft (Mac):</strong> the same as with Google: a one-way hash of your
            Microsoft account&apos;s identifier within its organization (or within Microsoft, for a personal account),
            the email address Microsoft gives and when you linked it. For a work or school account the address is kept
            only when Microsoft says the organization owns its domain. Not the tokens Microsoft signs.
          </li>
          <li>
            <strong>Your profile picture:</strong> after you sign in with Google or Microsoft, the Mac app shows that
            account&apos;s picture as your Sid profile picture. The app fetches it from Google or Microsoft itself and
            keeps it on your device; with sync on, it is synced with your profile&apos;s name and color, encrypted like
            your settings.
          </li>
          <li>
            <strong>A deletion you ask for on the website with Google alone:</strong> when you asked and from which
            device, until one of your devices confirms it, you cancel it, or it lapses after 7 days; when no device can
            confirm it, until the account is erased 72 hours later.
          </li>
          <li>
            <strong>Your devices:</strong> a random id for each, the name and platform it reports (for example
            &ldquo;MacBook Air&rdquo; and macOS), its public key, when it was added and when it last connected.
          </li>
          <li>
            <strong>What you sync, encrypted:</strong> bookmarks, history, open tabs, the reading list, settings, the list
            of your extensions and, if you sync them from a computer, saved passwords and addresses (never payment
            cards). On iPhone and iPad, saved passwords stay in the device&apos;s Keychain and are not synced. Each item
            is encrypted on your device with XChaCha20-Poly1305 before it is sent. With end-to-end encryption on, the keys
            stay on your devices.
          </li>
          <li>
            <strong>Tabs you send to another device</strong>, encrypted the same way. Each one waits until that device
            collects it, for at most 7 days.
          </li>
          <li>
            <strong>A push token</strong>, only if you turn on notifications for received tabs on iPhone or iPad. The
            notification we ask Apple to deliver carries no address or title; your device decrypts the tab and names it.
          </li>
        </ul>
        <h3>What the server can see</h3>
        <p>
          Only what it needs to store and deliver your data: which kinds of data you sync, how many items there are and
          how large they are (sizes are padded), when each was written and by which of your devices, how much of your
          100 MB of storage you use, and when your devices connect.
        </p>
        <h3>What it does not keep</h3>
        <p>
          The service does not log email addresses, IP addresses, item ids or contents. It uses your IP address while it
          answers a request, and counts requests per address in memory for a short time to stop abuse. Our web server
          keeps no access log.
        </p>
      </Part>

      <Part id="use" title={parts.use}>
        <p>
          We use the information in part 3 only to run the account service: to sign you in, sync your devices, deliver
          the tabs you send, protect accounts (rate limits, and a pause after repeated wrong passwords) and answer you
          when you write to us.
        </p>
        <p>
          We do not show ads, build profiles, sell data or share it for marketing. We share information only with the
          company that hosts our server, which stores it for us; with Apple, which delivers notifications when you turn
          them on; and with authorities when the law requires it. If you sign in with Google, Google knows you signed in
          to Sid, as with any site that uses its sign-in; we send Google nothing. The same holds for Microsoft. With Sign in with Apple, Apple knows the same,
          and we send Apple only the calls that trade and revoke its token for Sid. Even then we can hand over only what we hold: with
          end-to-end encryption on, what you sync is ciphertext we cannot read; with it off, we also hold the sealed copy
          of your key that can open it.
        </p>
      </Part>

      <Part id="keeping" title={parts.keeping}>
        <ul>
          <li>Your account and what you sync are kept while the account exists.</li>
          <li>
            When you delete an item, a small encrypted note of the deletion is kept for 90 days so that your other devices
            learn of it.
          </li>
          <li>Removing a device, or signing out on it, deletes its sessions, its open tabs and the tabs waiting for it.</li>
          <li>
            To delete your account, open <strong>Settings &gt; Sid Account &gt; Delete account</strong> in Sid on any of
            your devices: the server erases the account, its devices and everything stored for it at once. On the{" "}
            <a href="/account/">account page</a>, confirming with your password does the same. With Google alone, the
            website asks one of your devices to confirm; if none of them was used in the last 30 days, the account is
            erased after 72 hours. Until then, any of your devices can keep the account.
          </li>
          <li>
            We keep no regular backups of the database. Before an update that changes how the database is stored, we keep
            one copy on the same server for up to 30 days, so that the update can be undone; an account deleted in that
            time stays in that copy until it is removed.
          </li>
          <li>
            You can also ask us to delete your account, or for a copy of what the server holds for it, at{" "}
            <a href="mailto:sid@helpmesid.com">sid@helpmesid.com</a>.
          </li>
        </ul>
      </Part>

      <Part id="google" title={parts.google}>
        <h3>Signing in with Google</h3>
        <p>
          On this website and in the Sid apps you can sign in to your Sid account with Google. Sid asks Google only for
          your basic profile and email address (<code>openid</code>, <code>email</code>, <code>profile</code>). The token
          Google signs goes to our account service, which checks it and keeps only what part 3 lists: a hash of your
          Google account&apos;s identifier and your email address. With end-to-end encryption on, signing in with Google
          gives nobody, Google and us included, the keys to what you sync. With it off, whoever can sign in to your Google
          account can get what you sync through Sid. You can unlink Google on the account page, as long as the account
          keeps a way to sign in.
        </p>
        <h3>Gmail and Google Calendar (Mac)</h3>
        <p>
          On Mac you can connect a Google account so that Sid&apos;s assistant can read your Gmail and Google Calendar.
          Sid asks only for read-only access to them (<code>gmail.readonly</code>, <code>calendar.readonly</code>) and
          for your email address.
        </p>
        <p>
          The Google sign-in, and the mail and events Sid reads, stay on your Mac. They are never sent to us. Sid uses
          them only to answer your requests: when you ask the assistant about your mail or your calendar, the messages or
          events it needs go from your Mac to the AI provider you connected, for that request only.
        </p>
        <p>
          Sid does not use Google user data for advertising, does not sell it, does not use it to train AI models, and no
          person reads it. You can disconnect Google at any time in Sid&apos;s settings or on your{" "}
          <a href="https://myaccount.google.com/connections">Google Account</a>.
        </p>
        <p>
          Sid&apos;s use and transfer to any other app of information received from Google APIs will adhere to the{" "}
          <a href="https://developers.google.com/terms/api-services-user-data-policy">
            Google API Services User Data Policy
          </a>
          , including the Limited Use requirements.
        </p>
      </Part>

      <Part id="website" title={parts.website}>
        <p>
          This website sets no cookies and runs no analytics; its fonts come from the site itself. The one outside script
          is Google&apos;s sign-in button, which only the account page loads, from accounts.google.com: Google&apos;s{" "}
          <a href="https://policies.google.com/privacy">privacy policy</a> covers what it collects, and Google may set
          its own cookies when you use it. On that page, requests carry the site&apos;s address without the path,
          which Google&apos;s sign-in needs; the rest of the site sends no referrer.
          The page asks the account service on the same server whether it is up (<code>/v1/info</code>). If you switch
          between light and dark, the choice is saved in your browser only. Our web server keeps no access log.
        </p>
        <p>
          With Google, the website holds no keys at all. With an email and password, the account page runs Sid&apos;s own
          key code in your browser (the same code as the apps, built from Sid&apos;s
          source). Your password is turned into keys there and is never sent; the service receives only the key that
          proves it, as with the apps. While you are signed in, the page keeps a session in this browser tab only
          (sessionStorage), limited to managing the account: it cannot read or change what you sync. The website appears
          in your device list as &ldquo;Sid website&rdquo; until you sign out, which removes it. Unlike the installed
          app, a web page is code our server sends each time you open it, so it is only as trustworthy as the server; if
          you prefer, create and manage your account in the app.
        </p>
      </Part>

      <Part id="security" title={parts.security}>
        <p>
          What you sync is encrypted end to end, connections use TLS, your password is turned into keys with Argon2id on
          your device, and session tokens are stored only as hashes. No system is perfectly secure: if we learn of a
          breach that affects your account, we will tell you what happened.
        </p>
      </Part>

      <Part id="children" title={parts.children}>
        <p>
          Sid accounts are not meant for children under 14. If you believe a child under 14 has made an account, write
          to us and we will delete it.
        </p>
      </Part>

      <Part id="rights" title={parts.rights}>
        <p>
          Depending on where you live, laws such as the EU and UK GDPR, Korea&apos;s Personal Information Protection Act
          or California&apos;s CCPA give you rights over your personal information: to see it, correct it, delete it,
          receive a copy of it and object to how it is used.
        </p>
        <p>
          In the app you can see your devices, remove them and delete your account. For anything else, write to{" "}
          <a href="mailto:sid@helpmesid.com">sid@helpmesid.com</a>; we answer within 10 days. You may also complain to
          your data protection authority.
        </p>
      </Part>

      <Part id="changes" title={parts.changes}>
        <p>
          When this policy changes, we will post the new version here with a new date. If a change affects what we keep
          or how we use it, we will tell you in the app or by email before it takes effect.
        </p>
      </Part>

      <Part id="contact" title={parts.contact}>
        <p>
          Questions, requests or complaints: <a href="mailto:sid@helpmesid.com">sid@helpmesid.com</a>.
        </p>
      </Part>
    </LegalPage>
  );
}
