import type { Metadata } from "next";
import LegalPage, { Part } from "../../components/legal/LegalPage";

const title = "Terms of service";
const description = "The terms for using Sid, a Sid account and this website.";

export const metadata: Metadata = {
  title: `${title} — Sid`,
  description,
  alternates: { canonical: "/terms/" },
  openGraph: { title: `${title} — Sid`, description, url: "/terms/", siteName: "Sid", type: "website" },
};

// The parts in page order; the list beside the text is made from them.
const parts = {
  using: "Using Sid",
  account: "Sid accounts",
  fair: "Fair use",
  data: "Your data",
  ai: "AI features",
  others: "Other services and websites",
  ending: "Changes, suspension and ending",
  warranty: "No warranty",
  liability: "Limitation of liability",
  changes: "Changes to these terms",
  contact: "Contact",
};

export default function TermsPage() {
  return (
    <LegalPage
      title={title}
      lead={
        <>
          These terms apply when you use Sid for Mac, Sid for iPhone and iPad, a Sid account or this website. By using
          them you agree to these terms and to our <a href="/privacy/">privacy policy</a>. “We” means the team that makes
          Sid.
        </>
      }
      updated={{ iso: "2026-12-12", text: "12 December 2026" }}
      toc={Object.entries(parts)}
    >
      <Part id="using" title={parts.using}>
        <p>
          Sid is free. You may install it on devices you own or control and use it for personal or work purposes, under
          the license that comes with it.
        </p>
        <p>
          Sid shows websites made by others. We do not control them and are not responsible for their content, products
          or practices. Use Sid lawfully: you are responsible for what you do with it, including the sites you visit and
          what you download.
        </p>
      </Part>

      <Part id="account" title={parts.account}>
        <ul>
          <li>A Sid account is optional. To create one you must be at least 14 and use an email address you control.</li>
          <li>
            Keep your password and your recovery key safe. What you sync is encrypted with keys only your devices hold, so
            if you lose both, nobody, including us, can recover it.
          </li>
          <li>
            You are responsible for what happens in your account. If you think someone else can use it, change your
            password, remove the devices you do not know and tell us.
          </li>
          <li>One person per account. Do not create accounts by automated means or to get around limits.</li>
        </ul>
      </Part>

      <Part id="fair" title={parts.fair}>
        <p>Everyone who uses the account service shares it. Do not:</p>
        <ul>
          <li>use it to break the law or the rights of others;</li>
          <li>attack, probe, scan or overload it, or try to get into accounts that are not yours;</li>
          <li>
            get around its limits, such as the 100 MB of storage per account and the limits on requests and sent tabs;
          </li>
          <li>use it to store or spread malware or spam;</li>
          <li>resell it, or offer it as part of another service, without our written permission.</li>
        </ul>
        <p>We may change the limits to keep the service working for everyone.</p>
      </Part>

      <Part id="data" title={parts.data}>
        <p>
          What you sync belongs to you. It is encrypted on your devices before it reaches us, so we cannot see it, and
          you are responsible for it being lawful. You allow us only to store your encrypted data and deliver it to your
          devices so that the service works.
        </p>
      </Part>

      <Part id="ai" title={parts.ai}>
        <ul>
          <li>
            On Mac, Sid&apos;s assistant runs on the AI provider you connect with your own key (OpenRouter or OpenAI). That
            provider&apos;s terms apply to your use of it, and any fees it charges are yours.
          </li>
          <li>AI answers can be wrong or incomplete. Check anything important before you rely on it.</li>
          <li>
            The assistant can act in pages when you ask it to, for example fill in a form or press a button. You are
            responsible for what you ask it to do. Check actions that matter, such as purchases, messages or changes to
            your accounts, before you confirm them.
          </li>
        </ul>
      </Part>

      <Part id="others" title={parts.others}>
        <p>
          Some features use services run by others: search engines, AI providers, Google (Gmail, Calendar, Translate,
          Web Risk and the Chrome Web Store), list hosts, Have I Been Pwned, secure DNS providers, the Tor network,
          Apple&apos;s push service and GitHub. Their terms and privacy policies apply to your use of them, and we are not
          responsible for them. Our <a href="/privacy/#services">privacy policy</a> lists what each one receives.
        </p>
      </Part>

      <Part id="ending" title={parts.ending}>
        <ul>
          <li>We may change, add or remove features of Sid and of the account service.</li>
          <li>
            You can delete your account at any time in <strong>Settings &gt; Sid Account &gt; Delete account</strong>.
          </li>
          <li>
            We may suspend or close an account that breaks these terms or harms the service or other people. Where we can,
            we will tell you first, and why.
          </li>
          <li>
            If we stop running the account service, we will say so at least 30 days ahead where we can. What is on your
            devices stays with you.
          </li>
        </ul>
      </Part>

      <Part id="warranty" title={parts.warranty}>
        <p>
          Sid and the account service are provided “as is” and “as available”. To the extent the law allows, we give no
          warranties of any kind, express or implied, including that they will be free of errors, secure, always
          available or fit for a particular purpose. Keep your own copies of anything important.
        </p>
      </Part>

      <Part id="liability" title={parts.liability}>
        <p>
          To the extent the law allows, we are not liable for indirect, incidental, special or consequential damages, or
          for lost data, profits or revenue, that come from your use of Sid or the account service. Our total liability
          for any claim about them is limited to the greater of what you paid us for them in the 12 months before the
          claim and US$50.
        </p>
        <p>
          Nothing in these terms limits liability that the law does not allow to be limited, such as liability for
          intent or gross negligence, or takes away your rights as a consumer.
        </p>
      </Part>

      <Part id="changes" title={parts.changes}>
        <p>
          We may update these terms. We will post the new version here with a new date and, for significant changes,
          tell you in the app or by email before they take effect. If you keep using Sid or your account after that, the
          new terms apply; if you do not agree, you can stop using Sid and delete your account.
        </p>
      </Part>

      <Part id="contact" title={parts.contact}>
        <p>
          Questions about these terms: <a href="mailto:sid@acornapply.com">sid@acornapply.com</a>.
        </p>
      </Part>
    </LegalPage>
  );
}
