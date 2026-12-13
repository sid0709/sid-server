import { pageOf } from "../demo";
import { MacIcon } from "../icons";
import type { DemoBrowser } from "../useDemoBrowser";
import SiteIcon from "./SiteIcon";

// The strip of tabs across the top (chrome/tabs/horizontal.rs and horizontal/tab.rs), with the same widths: tabs share
// what is left after the window's buttons, the workspace badge and the new tab button, 216 px at most, and the tab in
// front never narrower than 112 px.

const INSET = 78;
const BADGE = 20;
const NEW_TAB = 30;
const DRAG = 24;
const TRAILING = 14;
const GAP = 4;
const PADDING = 2;
const MIN_TAB = 36;
const MIN_ACTIVE = 112;
const MAX_TAB = 216;

function measure(count: number, width: number): { page: number; active: number } {
  const limit = Math.max(0, width - (INSET + BADGE + NEW_TAB + DRAG) - GAP * 4 - TRAILING);
  const available = limit - 2 * PADDING - Math.max(0, count - 1) * GAP;
  const page =
    available < count * MIN_ACTIVE
      ? Math.max((available - MIN_ACTIVE) / Math.max(count - 1, 1), MIN_TAB)
      : Math.min(MAX_TAB, Math.max(MIN_TAB, available / Math.max(count, 1)));
  return { page, active: Math.max(page, MIN_ACTIVE) };
}

/** What a tab of a width has room for (`Fit::of`): its × and its title. */
function fit(width: number, active: boolean) {
  return active ? { close: width >= 64, title: width >= 104 } : { close: width >= 96, title: width >= 44 };
}

export default function MacTabStrip({ browser, width, dark }: { browser: DemoBrowser; width: number; dark: boolean }) {
  const sizes = measure(browser.tabs.length, width);
  return (
    <div className="pm-strip">
      <div className="pm-lights" aria-hidden="true">
        <i />
        <i />
        <i />
      </div>
      <div className="pm-badge" title="Workspace: Main">
        <MacIcon name="home" size={11.4} />
      </div>
      <div className="pm-tabs" role="tablist" aria-label="Tabs">
        {browser.tabs.map((tab, index) => {
          const active = tab.id === browser.active.id;
          const tabWidth = active ? sizes.active : sizes.page;
          const room = fit(tabWidth, active);
          const atEdges = room.close || room.title;
          const address = tab.history[tab.index];
          const title = pageOf(address).title;
          return (
            <div
              key={tab.id}
              className="pm-tab"
              role="tab"
              aria-selected={active}
              tabIndex={0}
              data-active={active || undefined}
              title={title}
              onMouseDown={() => browser.select(tab.id)}
              onKeyDown={(event) => event.key === "Enter" && browser.select(tab.id)}
              style={{
                width: tabWidth,
                gap: room.title ? 8 : 4,
                padding: atEdges ? `0 ${room.close ? 4 : 10}px 0 10px` : 0,
                justifyContent: atEdges ? undefined : "center",
                marginRight: index < browser.tabs.length - 1 ? GAP : 0,
              }}
            >
              {tab.loading ? (
                <MacIcon name="spinner" size={15} color="var(--accent)" style={{ animation: "pm-turn 0.9s linear infinite" }} />
              ) : (
                <SiteIcon address={address} size={15} dark={dark} />
              )}
              {room.title && <span className="pm-tab-title">{title}</span>}
              {!room.title && room.close && <span style={{ flex: 1 }} />}
              {room.close && (
                <button
                  type="button"
                  className="pm-round pm-tab-close"
                  aria-label={`Close ${title}`}
                  onMouseDown={(event) => event.stopPropagation()}
                  onClick={() => browser.close(tab.id)}
                >
                  <MacIcon name="close" size={11} />
                </button>
              )}
            </div>
          );
        })}
      </div>
      <button type="button" className="pm-round" style={{ width: NEW_TAB, height: NEW_TAB }} aria-label="New tab" onClick={() => browser.open()}>
        <MacIcon name="plus" size={15} />
      </button>
      <div style={{ flex: 1 }} />
    </div>
  );
}
