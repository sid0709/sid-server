// The toolbar and the bookmarks under the strip (desktop/src/toolbar*, chrome/bookmarks.rs): back, forward and
// reload, the address with the agent's chip, the star and the link, then extensions, shields, the profile and the menu.

import { AppIcon, FavBadge, SidMarkGlyph } from "./icons";
import { FAV } from "./missions";
import { PAGES, activePage, activeTab, type ShowView } from "./view";

export function Toolbar({ view }: { view: ShowView }) {
  const page = PAGES[activePage(view)];
  const start = !page.host;
  const loading = !!activeTab(view).loading;
  const stands = view.run?.stands;
  const word = stands === "working" ? "Working" : stands === "leave" ? "Needs you" : stands === "taken" ? "Paused" : "Idle";
  return (
    <div className="sw-toolbar">
      <span className="sw-nav" data-off={view.tabs.length < 2 && !view.sent ? true : undefined}>
        <AppIcon name="back" size={18} />
      </span>
      <span className="sw-nav" data-off>
        <AppIcon name="forward" size={18} />
      </span>
      <span className="sw-nav">
        <AppIcon name={loading ? "close" : "reload"} size={17} />
      </span>
      <div className="sw-address">
        <span className="sw-inner">
          {page.fav ? <FavBadge fav={page.fav} size={16} /> : <span className="sw-blank" />}
        </span>
        <span className="sw-url">
          {start ? (
            <span className="sw-host">Start Page</span>
          ) : (
            <>
              <span className="sw-host">{page.host}</span>
              <span className="sw-path">{page.path}</span>
            </>
          )}
        </span>
        <span className="sw-chip" data-word={word}>
          <SidMarkGlyph size={20} />
          <span>{word}</span>
        </span>
        {!start && (
          <>
            <span className="sw-inner">
              <AppIcon name="star" size={16} />
            </span>
            <span className="sw-inner sw-linkbtn">
              <AppIcon name="link" size={15} />
            </span>
          </>
        )}
      </div>
      <span className="sw-tool">
        <AppIcon name="puzzle" size={17} />
      </span>
      <span className="sw-tool">
        <AppIcon name="guard" size={17} />
      </span>
      <span className="sw-tooldiv">
        <i />
      </span>
      <span className="sw-tool">
        <span className="sw-avatar">ER</span>
      </span>
      <span className="sw-tool">
        <AppIcon name="menuDots" size={18} />
      </span>
    </div>
  );
}

const BOOKMARKS = [
  { name: "Daybook", fav: FAV.cal, host: "daybook.example" },
  { name: "Pigeon Mail", fav: FAV.mail, host: "mail.example" },
  { name: "Gridline", fav: FAV.sheet, host: "gridline.example" },
  { name: "Skyhop", fav: FAV.skyhop, host: "skyhop.example" },
  { name: "Northbeam", fav: FAV.north, host: "northbeam.example" },
];

export function Bookmarks({ view }: { view: ShowView }) {
  const host = PAGES[activePage(view)].host;
  return (
    <div className="sw-marks">
      <span className="sw-markrow">
        {BOOKMARKS.map((b) => (
          <span key={b.name} className="sw-mark" data-on={b.host === host || undefined}>
            <FavBadge fav={b.fav} size={16} />
            {b.name}
          </span>
        ))}
        <span className="sw-mark sw-folder">
          <AppIcon name="folder" size={15} />
          Work
        </span>
      </span>
      <span className="sw-mark sw-all">
        <AppIcon name="bookmark" size={15} />
        All Bookmarks
      </span>
    </div>
  );
}
