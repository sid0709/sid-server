import Brand from "../Brand";
import ThemeButton from "../ThemeButton";

// The bar on top of the policy pages and the account page: the way back to the home page, the theme switch and the download. The home
// page's own header links to its sections, which these pages do not have.
export default function LegalHeader() {
  return (
    <header className="site-header">
      <div className="container nav-inner">
        <Brand href="/" />
        <div className="nav-actions">
          <ThemeButton />
          <a href="/account/" className="btn btn-secondary btn-sm">
            Account
          </a>
          <a href="/#download" className="btn btn-primary btn-sm">
            Download
          </a>
        </div>
      </div>
    </header>
  );
}
