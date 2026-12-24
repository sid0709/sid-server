// The strip of tabs across the top, as the app draws it on a Mac with its default layout
// (desktop/src/chrome/tabs/horizontal): the window's buttons, the tab actions, the spaces, the tabs, and New Tab.

import { AppIcon, FavBadge } from "./icons";
import { PAGES, type ShowView } from "./view";

/** The room the tabs share: the 1024 px column less what stands before and after them. */
const TABS_ROOM = 724;
/** The app's measures for a tab: at most this wide, and the one in front never narrower than that. */
const MAX_WIDTH = 216;
const MIN_ACTIVE = 120;

export function Strip({ view }: { view: ShowView }) {
  const count = view.tabs.length;
  const room = TABS_ROOM - 24 - 2 * (count - 1);
  const even = Math.min(MAX_WIDTH, Math.floor(room / count));
  const front = Math.max(MIN_ACTIVE, even);
  const others = even < MIN_ACTIVE && count > 1 ? Math.floor((room - front) / (count - 1)) : even;
  return (
    <div className="sw-strip">
      <span className="sw-lights" aria-hidden="true">
        <i />
        <i />
        <i />
      </span>
      <span className="sw-actions">
        <AppIcon name="chevronDown" size={16} />
      </span>
      <span className="sw-spaces">
        <span className="sw-space">
          <span className="sw-spacemark">
            <AppIcon name="spaceSun" size={16} />
          </span>
          Main
        </span>
        <span className="sw-addspace">
          <AppIcon name="plus" size={14} />
        </span>
      </span>
      <span className="sw-div">
        <i />
      </span>
      <div className="sw-tabs">
        {view.tabs.map((tab, i) => {
          const page = PAGES[tab.page];
          const on = tab.id === view.active;
          const before = i > 0 && view.tabs[i - 1].id !== view.active;
          return (
            <span key={tab.id} className="sw-tab" data-on={on || undefined} data-tick={(before && !on) || undefined} data-hot={`tab-${tab.page}`} style={{ width: on ? front : others }}>
              {!on && <span className="sw-wash" />}
              <span className="sw-tabin">
                {tab.loading ? <span className="sw-spin" /> : page.fav ? <FavBadge fav={page.fav} size={16} /> : <span className="sw-blank" />}
                <span className="sw-title">{page.title}</span>
              </span>
              <span className="sw-x">
                <AppIcon name="tabClose" size={12} />
              </span>
            </span>
          );
        })}
      </div>
      <span className="sw-newtab">
        <AppIcon name="plus" size={17} />
      </span>
    </div>
  );
}
