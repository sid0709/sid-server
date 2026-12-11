import { vars } from "../../lib/css";
import OmniboxDemo from "./OmniboxDemo";
import TabsDemo from "./TabsDemo";

export default function Features() {
  return (
    <section id="features">
      <div className="container">
        <div className="section-head" data-reveal>
          <span className="eyebrow">ESSENTIALS</span>
          <h2>
            A browser that is <span className="grad">good at being a browser.</span>
          </h2>
          <p className="section-lead">
            Fast tab ergonomics, a sharp address bar, everyday page tools, and full extension support before you ever
            open the agent.
          </p>
        </div>

        <div className="features-grid">
          <article className="card f-tabs" data-spot data-reveal>
            <h3>Tabs &amp; Workspaces</h3>
            <p>
              Vertical tab rail or top tabs, pinned tabs, colored tab groups you can save and reopen, workspaces, tab
              search (⇧⌘A or @tabs), hover previews, multi-select, split view, and drag to reorder or tear off.
            </p>
            <TabsDemo />
          </article>

          <article className="card f-address" data-spot data-reveal style={vars({ "--d": 1 })}>
            <h3>Address bar</h3>
            <p>
              Search and URL in one box. Suggestions from history, bookmarks, and open tabs, &quot;switch to tab&quot;,
              and scopes like @tabs and @history.
            </p>
            <OmniboxDemo />
          </article>

          <article className="card f-tools" data-spot data-reveal>
            <h3>Page tools</h3>
            <p>
              Reader mode, built-in translation, find, per-site zoom, PDF viewer, picture-in-picture, print or save as
              PDF, QR code for a page, and copy a link without tracking parameters.
            </p>
            <div className="tag-row">
              <span className="tag">Reader</span>
              <span className="tag">Translate</span>
              <span className="tag">Clean link</span>
              <span className="tag">QR</span>
              <span className="tag">PiP</span>
            </div>
          </article>

          <article className="card f-library" data-spot data-reveal style={vars({ "--d": 1 })}>
            <h3>Library &amp; Import</h3>
            <p>
              Bookmarks and folders, searchable history, download manager, and direct import from Chrome, Edge, Safari,
              and Firefox.
            </p>
            <div className="tag-row">
              <span className="tag">Chrome</span>
              <span className="tag">Edge</span>
              <span className="tag">Safari</span>
              <span className="tag">Firefox</span>
            </div>
          </article>

          <article className="card f-ext" data-spot data-reveal style={vars({ "--d": 2 })}>
            <h3>Extensions everywhere</h3>
            <p>
              Chrome Web Store extensions work on desktop. On iPhone and iPad, web extensions run cleanly through
              WebKit.
            </p>
            <div className="vignette split-vignette">
              <span>
                <strong>Desktop:</strong> Chrome Web Store compatible
              </span>
              <span>
                <strong>iOS / iPadOS:</strong> Native WebKit web extensions
              </span>
            </div>
          </article>
        </div>
      </div>
    </section>
  );
}
