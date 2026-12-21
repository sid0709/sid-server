// The show's window around the page: tabs down the left side with the mission's chip at the foot, and the toolbar and
// bookmarks across the top, as Sid draws them in its side-tabs layout.

import { FAV, MISSIONS } from "./missions";
import { FavBadge, Icon, SidAvatar } from "./icons";
import { PAGES, type ShowView } from "./view";

function MissionChip({ view }: { view: ShowView }) {
  const m = view.mission;
  if (!m) return null;
  const mission = MISSIONS[view.chapter];
  const at = m.st.findIndex((state) => state !== "done");
  const line =
    m.state === "done"
      ? "Done"
      : m.state === "waiting"
        ? mission.steps[at]?.card?.kicker === "Your turn"
          ? "Your turn"
          : "Waiting for your OK"
        : `Working · step ${at + 1} of ${m.st.length}`;
  return (
    <div className="ss-mchip" data-state={m.state}>
      <SidAvatar size={30} />
      <div>
        <b>{mission.title}</b>
        <span>{line}</span>
      </div>
    </div>
  );
}

export function TabRail({ view }: { view: ShowView }) {
  return (
    <nav className="ss-rail" aria-label="Tabs">
      <div className="ss-lights" aria-hidden="true">
        <i />
        <i />
        <i />
        <span className="ss-railbtn">
          <Icon name="chevron" size={15} stroke={2.4} />
        </span>
      </div>
      <div className="ss-favs">
        {[
          ["Pigeon Mail", FAV.mail],
          ["Daybook", FAV.cal],
          ["Studio Docs", FAV.docs],
          ["Gridline", FAV.sheet],
        ].map(([name, fav]) => (
          <span key={name as string} className="ss-favtile" title={name as string}>
            <FavBadge fav={fav as typeof FAV.mail} size={22} />
          </span>
        ))}
      </div>
      <div className="ss-space">
        <span className="ss-spaceicon" aria-hidden="true" />
        <b>Work</b>
        <Icon name="more" size={18} stroke={3} />
      </div>
      <div className="ss-newtab">
        <Icon name="plus" size={15} />
        <span>New Tab</span>
        <kbd>⌘T</kbd>
      </div>
      <div className="ss-tabs">
        {view.tabs.map((tab) => {
          const page = PAGES[tab.page];
          return (
            <div key={tab.id} className="ss-tab" data-on={tab.id === view.active || undefined}>
              {page.fav ? <FavBadge fav={page.fav} size={16} /> : <span className="ss-blankfav" aria-hidden="true" />}
              <span className="ss-tabtitle">{page.title}</span>
              {tab.byAgent && <i className="ss-agentdot" aria-label="The agent is using this tab" />}
            </div>
          );
        })}
      </div>
      <MissionChip view={view} />
      <div className="ss-railfoot" aria-hidden="true">
        <Icon name="archive" size={17} />
        <span className="ss-railspaces">
          <i data-on />
          <Icon name="sun" size={16} />
          <Icon name="plane" size={16} />
        </span>
        <Icon name="plus" size={17} />
      </div>
    </nav>
  );
}

export function Toolbar({ view }: { view: ShowView }) {
  const page = PAGES[view.tabs.find((tab) => tab.id === view.active)?.page ?? "newtab"];
  return (
    <>
      <div className="ss-top">
        <span className="ss-navbtns" aria-hidden="true">
          <Icon name="back" size={18} />
          <Icon name="forward" size={18} />
          <Icon name="reload" size={16} />
        </span>
        <div className="ss-address">
          {page.fav ? <FavBadge fav={page.fav} size={16} /> : <Icon name="search" size={15} />}
          <span className="ss-url">
            {page.url ? (
              <>
                <b>{page.url.split("/")[0]}</b>
                {page.url.slice(page.url.indexOf("/") === -1 ? page.url.length : page.url.indexOf("/"))}
              </>
            ) : (
              "Search tabs, the web, or type an address"
            )}
          </span>
          <Icon name="star" size={16} />
          <Icon name="link" size={16} />
        </div>
        <span className="ss-tools" aria-hidden="true">
          <Icon name="puzzle" size={17} />
          <span className="ss-me">ER</span>
          <Icon name="more" size={18} stroke={3} />
        </span>
      </div>
      <div className="ss-bookmarks" aria-hidden="true">
        <span>
          <FavBadge fav={FAV.mail} size={14} /> Pigeon Mail
        </span>
        <span>
          <FavBadge fav={FAV.cal} size={14} /> Daybook
        </span>
        <span className="ss-allbm">All bookmarks</span>
      </div>
    </>
  );
}
