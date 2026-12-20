// Made by scripts/make_changelog.py from the Sid app's commit history: edit that, not this.
// Newest first. `kind` is new, fix or faster; `note` is what the change did, in a few sentences.

export type Change = {
  date: string;
  version: string;
  kind: "new" | "fix" | "faster";
  area: string;
  title: string;
  note: string;
};

export const changes: Change[] = [
 {
  "date": "2026-12-19",
  "version": "1.152.1",
  "kind": "fix",
  "area": "split view",
  "title": "The chip stands in a notch of the page's corner, and the ring goes round it",
  "note": "The chip (a × alone on the pane in front, the site's mark, name and × on the other) hung under the ring in a foot of its own, which looked stuck on. On a Mac it now stands in the page's bottom-right corner, as in Chrome: the page gives up the corner (the engine cuts it out of the page's window, 1.151.1), the ring steps in round the cut with round corners, and the page keeps its 4 px margin from the ring all the way round, concave corner included."
 },
 {
  "date": "2026-12-19",
  "version": "1.152.0",
  "kind": "new",
  "area": "agent",
  "title": "Step by step, a fourth choice of how much the person takes part, in the panel and in Full Agent",
  "note": "The panel's pill chose Read only, Ask first or Auto; Full Agent showed no such choice at all. Now both offer the same four, from the most to the least the person takes part:"
 },
 {
  "date": "2026-12-19",
  "version": "1.151.1",
  "kind": "new",
  "area": "engine",
  "title": "A page can have a notch cut from its bottom-right corner",
  "note": "A split view's chip (the name and close of the pane behind) is meant to sit in the page's own corner, as in Chrome, instead of hanging under it. The page is a native window, so the corner has to be cut out of the window itself."
 },
 {
  "date": "2026-12-19",
  "version": "1.151.0",
  "kind": "new",
  "area": "full agent",
  "title": "Sid's cursor moves over the page, as the canvas draws it",
  "note": "The run already moves a cursor on its tab for the person (the page script's cursor), but Full Agent shows the tab as a picture, so it never moved there. The page port now tells the window each move, and Full Agent draws Sid's cursor over the tab's picture where the page shows it: the page script's blue arrow with Sid's name, as the canvas has it. It glides to each new place in 0.7 s with the canvas's easing, rings where it pressed, and while its mission works it rings softly every 2.8 s, so the person sees Sid at work. Dim, as \"Sid waits\", while the person drives the tab."
 },
 {
  "date": "2026-12-19",
  "version": "1.150.0",
  "kind": "new",
  "area": "full agent",
  "title": "The chat field takes several lines",
  "note": "Return sends and Shift-Return (or Option-Return) breaks the line, as a chat app has it. The composer's text wraps at the field's width and the field grows with its lines up to eight rows; past them the text scrolls with the cursor. Up and Down move between rows, keeping the column they began at across shorter rows, and go to the start or the end past the first or last. A paste keeps its lines. The field of one row (the answer to a question's detail, a secret) keeps to one row as before."
 },
 {
  "date": "2026-12-19",
  "version": "1.149.0",
  "kind": "new",
  "area": "full agent",
  "title": "The chat field holds the Stop of the mission at work",
  "note": "While the mission the conversation shows works, the composer's round button is its Stop (a square on ink), where the person looks, as a chat app has it; the arrow comes beside it once there are words to tell the run. The header's × did the same, but read as closing the mission. The view now redraws as the person types, so the buttons follow the field at once."
 },
 {
  "date": "2026-12-19",
  "version": "1.148.2",
  "kind": "fix",
  "area": "full agent",
  "title": "The page in the middle is sharp, and its inside keeps to the ring's round corners",
  "note": "Every picture of a mission's tab was made at most 640 by 400 pixels for the dock's small cards, and the page in the middle of the screen, some 800 points wide, drew that same picture several times larger: blurred. A preview is now two pictures: the small one for the dock, and one as large as the page needs (at most 1920 by 1440), so a Retina screen draws it smaller, never larger. Replaced previews, and those of runs that ended, now leave the GPU's atlas: GPUI keeps an image there until told."
 },
 {
  "date": "2026-12-19",
  "version": "1.148.1",
  "kind": "fix",
  "area": "hutchpet",
  "title": "Only the sloth shows, with no glass backing or shadow behind it",
  "note": "GPUI opens every window as a titled one, even with no title bar, and never turns the shadow off, so macOS drew a titled window's rounded glass backing and shadow behind the pet's clear canvas. The pet's panel now turns borderless right after it opens (keeping the non-activating bit), with no shadow over a clear background."
 },
 {
  "date": "2026-12-19",
  "version": "1.148.0",
  "kind": "new",
  "area": "hutchpet",
  "title": "Sid's sloth floats over every app and acts out what the agent does",
  "note": "The owner asked for a floating HutchPet like Codex's, from the sloth clips made in sloth-studio and mapped with Higgsfield Muse."
 },
 {
  "date": "2026-12-19",
  "version": "1.147.3",
  "kind": "new",
  "area": "agent",
  "title": "Sid's logo is the agent's mark everywhere, in place of the gradient disc",
  "note": "Owner 12-19: the agent button used a gradient circle; use the product logo (the sid svg) instead, appropriately across the app. design_ui::agent_mark now draws assets/sid-logo.svg (served as ui/sid-logo) in a new token, SID_BLUE (#3D6CF5, the logo's colour), so every place that showed the disc changes at once: the toolbar's Agent button, the agent panel's header and its reply marks, the vertical tabs' agent card, and Full Agent's marks. The unused turn of the gradient (AGENT_MARK_ANGLE) is gone; AGENT_MARK stays for the ring round a page the agent works in and the \"in use\" colours."
 },
 {
  "date": "2026-12-18",
  "version": "1.147.2",
  "kind": "new",
  "area": "vertical tabs",
  "title": "A split view is one row of two half-width cards, as in Chrome",
  "note": "The sidebar's list stacked the two tabs of a split view on a tray, two rows tall. Chrome puts them on one row, side by side, each a card of half the row with its own icon, title and ×; so does the list now. With the split view in front both cards are the card of the tab in front (white, with the row's shadow), and without it both are plain. A tab's press, hover, menu, drag and × are each half's own, as for any row. The tabs of a group stand further in: the row does, and not the icon inside the half."
 },
 {
  "date": "2026-12-18",
  "version": "1.147.1",
  "kind": "fix",
  "area": "split view",
  "title": "A press anywhere on a blank pane brings it to the front",
  "note": "Only the words \"Enter an address\" in a blank pane took a press, so a click on the rest of the pane did nothing and the focus stayed on the other side. The pane's whole card is the target now: it comes to the front and asks for an address, as a press on a page's pane brings that page to the front."
 },
 {
  "date": "2026-12-18",
  "version": "1.147.0",
  "kind": "new",
  "area": "split view",
  "title": "A tab's menu shows it with the page in front, and two picked tabs have an entry",
  "note": "\"Add Tab to New Split View\" on a tab other than the page in front now shows the two together: the page in front on the left and still in front, the tab on the right. It was the tab and a new blank tab, so a person who looked at tab 1 and chose it on tab 2 got tab 2 and a blank one. When the two cannot be paired (the tab is the page in front, or one is pinned or already in a split view) it keeps opening the tab beside a new tab."
 },
 {
  "date": "2026-12-18",
  "version": "1.146.4",
  "kind": "fix",
  "area": "tasks",
  "title": "The search of the task manager has its text and its magnifier on one line",
  "note": "The text of the search sat about 4 points lower than the magnifier and than the caret. The editor reads the height of its line from the window's text style, and GPUI paints what is deferred (the popups, as this dialog is) without that style: the editor laid itself out 17 points high from the window's 13 over 17, then painted its text as if the line were 26 (GPUI's default), which puts the text lower in its box than the caret is. The tab search and the other dialogs say their own text size and line height, so they were not hit."
 },
 {
  "date": "2026-12-18",
  "version": "1.146.3",
  "kind": "fix",
  "area": "strip",
  "title": "The space in front shows its name in the windows people work in",
  "note": "In the strip across the top the chip of the space in front showed its name only in a window wider than 1,320 px, as the canvas draws it, and was a glyph alone at 1,320 and under, so most windows showed no name for the space the tabs were in."
 },
 {
  "date": "2026-12-18",
  "version": "1.146.2",
  "kind": "fix",
  "area": "workspaces",
  "title": "The list of workspaces opens above the foot when the foot opened it",
  "note": "A right press on a workspace at the foot of the sidebar opened the list under the row with the workspace's name, at the top of the sidebar, a whole window away from where it was pressed: the list always hung from that row, which is where the button that used to be its only opener stands."
 },
 {
  "date": "2026-12-18",
  "version": "1.146.1",
  "kind": "fix",
  "area": "tasks",
  "title": "The memory column of the task manager is wide enough for its head and caret",
  "note": "\"Memory footprint\" with the caret that marks it as the order took 133 points of a 132 wide column, so its head ran into the name column's. The column is 148."
 },
 {
  "date": "2026-12-18",
  "version": "1.146.0",
  "kind": "new",
  "area": "tasks",
  "title": "An icon before each task, and a double press on a tab's task goes to the tab",
  "note": "Chrome's task manager puts an icon before every task and takes a double press on the page of a tab to that tab. Sid's did neither."
 },
 {
  "date": "2026-12-18",
  "version": "1.145.1",
  "kind": "new",
  "area": "tasks",
  "title": "Say in the diagnostics log what the first reads of the tasks found",
  "note": "The tab card's memory and the task manager have shown nothing twice without a way to tell why in a run that nobody watched. `runtime/task_notes.rs` writes a few lines, each once per launch, to `diagnostics.log` (area `tasks`):"
 },
 {
  "date": "2026-12-18",
  "version": "1.145.0",
  "kind": "new",
  "area": "tasks",
  "title": "The task manager as Chrome's, with Chrome's sizes on it and on the tab card",
  "note": "The task manager was a column of rows in a small popup. It is now a card in the middle of the page, laid out as Chrome's (chrome/browser/ui/views/task_manager_view.cc):"
 },
 {
  "date": "2026-12-18",
  "version": "1.144.0",
  "kind": "new",
  "area": "toolbar",
  "title": "A split view button before the address, and a split view starts at once",
  "note": "The owner asked for Chrome's split view icon in the toolbar, and for a split view to start at once, without choosing from the \"Open beside this tab\" list."
 },
 {
  "date": "2026-12-18",
  "version": "1.143.0",
  "kind": "new",
  "area": "workspaces",
  "title": "The first workspace can be removed too, while another is left",
  "note": "Main could not be removed, so a person who made workspaces of their own and wanted none of Main's was left with it. Now any workspace can be removed while there are two or more, Main as well; the last one cannot, and has no button for it. The list of workspaces offers the trash on every row for which that holds."
 },
 {
  "date": "2026-12-18",
  "version": "1.142.3",
  "kind": "fix",
  "area": "workspaces",
  "title": "A right press on a workspace in the sidebar lists the workspaces",
  "note": "The chips of the workspaces in the strip across the top list the workspaces when they are pressed with the right button, and remove or rename them from there. In the sidebar the same press on a workspace opened the menu of the tab bar, which has no row for the workspaces, so the list was out of reach by the right button."
 },
 {
  "date": "2026-12-18",
  "version": "1.142.2",
  "kind": "fix",
  "area": "tasks",
  "title": "Read a task's title, memory and processor use from CEF's C interface",
  "note": "The tab hover card and the task manager still showed no memory after 1.134.10: every task came back with no title, 0.0 % CPU, no memory and nothing that could be ended. The cause is the `cef` crate's safe `TaskManager::task_info`: it copies the caller's `TaskInfo` into a struct of its own, gives that to CEF and never copies the answer back, so what the caller holds stays as it was made. 1.134.10 kept the task manager observed so that Chromium measures, which is still needed, but it could not show a number that the wrapper never returned."
 },
 {
  "date": "2026-12-18",
  "version": "1.142.1",
  "kind": "fix",
  "area": "toolbar",
  "title": "The address beside the expanded sidebar fills the row, a normal gap from the buttons",
  "note": "Beside the expanded sidebar the address stood in the middle of the row, with room to either side for the window to be dragged by, as it does over a collapsed sidebar. That room grew with the window: the gap between Reload and the address was about a hundred points in an ordinary window, where the buttons are 4 apart."
 },
 {
  "date": "2026-12-18",
  "version": "1.142.0",
  "kind": "new",
  "area": "workspaces",
  "title": "A workspace is renamed where its name is drawn, like a title in Notion",
  "note": "The name of the workspace in front was only text. Pressing it, at the foot of the sidebar or in the row over the tabs, now turns it into a field in its place, with the name selected. Return or a press anywhere else (or the keys leaving the window) keeps what was typed; Escape lets it go. A name left empty changes nothing, except Main's, which goes back to being Main. The pencil of a row of the list of workspaces does the same in its row, with a tick that keeps it, and the form that used to ask for the name is gone."
 },
 {
  "date": "2026-12-18",
  "version": "1.141.0",
  "kind": "new",
  "area": "workspaces",
  "title": "The workspace in front shows its name, and its icon can be changed",
  "note": "At the foot of the sidebar every workspace was an icon, and the one the tabs are in was only lifted. Now that one has its name beside its icon, in the pill the canvas draws a row of Home, Chat and Calendar with, and the others stay icons alone."
 },
 {
  "date": "2026-12-18",
  "version": "1.140.0",
  "kind": "new",
  "area": "workspaces",
  "title": "A workspace can be removed, and its tabs move to Main",
  "note": "The list of workspaces could only grow. Each row of it now has a button that removes the workspace, after asking: its tabs are not closed, they go to Main, and the workspaces after it move up one place, in the tabs, in the tab each shows, in the groups that are folded, and in the recently closed tabs the profile shares between its windows. A window that showed the removed workspace shows Main."
 },
 {
  "date": "2026-12-18",
  "version": "1.139.0",
  "kind": "new",
  "area": "rail",
  "title": "The collapsed sidebar's flyout widens out of it and narrows back, over a moment",
  "note": "Resting the pointer on the collapsed sidebar opened the wide sidebar over the page at once, and leaving closed it at once. Now the flyout starts at the collapsed sidebar's width and widens to its own, with its content laid out at the full width and shown as far as it reaches, so each icon stays where it is as the names come out beside it. It takes the collapsed sidebar's place over the first third of its opening and gives it back over the last third of its closing, and turned round half way it goes back from where it is. The page's cut-out follows the flyout's box, so the page is shown again as it narrows."
 },
 {
  "date": "2026-12-18",
  "version": "1.138.2",
  "kind": "fix",
  "area": "popup",
  "title": "The profile card's mark has the canvas's shadow, not one twice as wide",
  "note": "The mark's `0 6px 16px` was handed to GPUI as it stood. GPUI takes a shadow's blur as the deviation of its Gaussian and CSS as twice that, which is the mistake design_tokens::shadow had (0ec75111, shadows are as wide as the canvas draws them). The mark goes through design_tokens::blur_radius now."
 },
 {
  "date": "2026-12-18",
  "version": "1.138.1",
  "kind": "fix",
  "area": "popup",
  "title": "A toolbar menu stands as high as it must to show all of it, as Chrome's does",
  "note": "With the window low on the screen there was too little room under the ⋮ button, and the menu was cut off above the Dock and scrolled (the panel's height was limited to what the screen left under the button). Chrome moves the menu up instead, over the toolbar and its button, and scrolls only a menu taller than the whole screen."
 },
 {
  "date": "2026-12-18",
  "version": "1.138.0",
  "kind": "new",
  "area": "toolbar",
  "title": "The address and the navigation are in the toolbar beside the expanded sidebar, with the bookmarks in a row under it",
  "note": "With the tabs down the side, the address was the second row of the sidebar and the toolbar beside it held the bookmarks and the buttons in one short row. Now the toolbar is the window's top row, as it is over a collapsed sidebar: back, forward, reload, the address and the buttons (extensions, profile, the menu, the shields) in one 48 px row, and the bookmarks in a row of their own under it. The sidebar keeps the window's buttons, the tab actions and the favorites, and has a button of its own at the end of its first row that narrows it to its icons."
 },
 {
  "date": "2026-12-18",
  "version": "1.137.2",
  "kind": "new",
  "area": "tabs",
  "title": "A split view's tab menu can swap the two sides, as Chrome's does",
  "note": "The tab menu of a tab that is in a split view lists \"Separate Split View\" and now also \"Swap Split View Sides\". It trades the two panes in the model (the tab that was on the left is on the right, and in the strip the two halves change places) and flips the divider's ratio, so each page keeps the width it had and simply stands on the other side."
 },
 {
  "date": "2026-12-18",
  "version": "1.137.1",
  "kind": "new",
  "area": "tabs",
  "title": "The sidebar's list shows a split view's two tabs on one tray",
  "note": "In the vertical list the two tabs of a split view were two rows like any others. They now stand on one tray (a rounded wash with the two rows in it, each with its icon, title and own ×), in the list and in a group's folder, and the list's \"Earlier\" part treats the pair as old only when both halves are, so that the rows are not parted. The lookup of the other half is the strip's (`partner_at`, in transitions.rs), which both now use."
 },
 {
  "date": "2026-12-18",
  "version": "1.137.0",
  "kind": "new",
  "area": "viewport",
  "title": "Each pane of a split view has a ring, and a chip under it with its ×",
  "note": "A split view drew its two pages in boxes with a 1 px border and nothing to close or name them. As in Chrome, each pane is now its page's card in a ring (2 px in the profile's accent on the pane in front, 1 px and faint on the other, within one 4 px margin so the pages do not move when the panes change places), and from the ring's foot, near its right end, hangs a chip: on the pane in front a × alone, on the other the site of its page with its icon and a ×. The × closes that pane's tab and the other stays as a tab of its own; a click on the other pane's chip brings that pane to the front; a right click opens the tab's menu."
 },
 {
  "date": "2026-12-18",
  "version": "1.136.0",
  "kind": "new",
  "area": "address",
  "title": "The address opens a command bar, as the canvas draws it",
  "note": "Pressing the address, or ⌘L, opens the canvas's command bar: a dialog 640 wide, 96 under the window's top, with a field that holds the page's address, selected, an \"esc\" keycap, the rows under it and the keys that move in it at its foot. With nothing changed it lists the other tabs of the workspace and what can be done (new tab, the agent, Full Agent mode, the tab layout, the other workspaces, a closed tab to reopen); with something typed it lists where that goes (open or search, in this tab or a new one, ask the agent), then the tabs, bookmarks and visited pages that match, what the search engine suggests and the commands. Up and Down move the highlight and keep it in view, the pointer moves it, Return opens it (the page's own address, left as it is, loads again), Escape or a press elsewhere closes it."
 },
 {
  "date": "2026-12-18",
  "version": "1.135.0",
  "kind": "new",
  "area": "tabs",
  "title": "A split view is one tab in the strip, in two halves with their own icon, title and ×",
  "note": "The strip drew the two tabs of a split view as two tabs, so a split view took two tabs' room and nothing showed they were a pair. As in Chrome, the pair is now one tab as wide as any other (`Item::Pair`, measured as one `Span`) drawn in two halves: each has its icon, its title and its own ×, and a press, click, drag and right click on a half are those of its tab. With either half in front the tab stands as the tab in front does (the surface with a flare at each foot), the half in front lies in a segment of its own, and the other washes under the pointer. A group counts the two tabs, a collapsed group shows the pair when either half is in front, and a tab closing between the halves leaves them one."
 },
 {
  "date": "2026-12-18",
  "version": "1.134.11",
  "kind": "fix",
  "area": "popup",
  "title": "Shadows are as wide as the canvas draws them, so a panel's edge no longer shows",
  "note": "GPUI's shadow shader takes a shadow's blur as the deviation of its Gaussian, and CSS, which the canvas is measured in, takes it as twice the deviation. design_tokens::shadow and design-ui's shadow_at passed the canvas's blur on as it stood, so every token shadow spread twice as far as the canvas draws it: a grey haze round each popup and, in the panel of its own that a toolbar menu stands in, one the panel's edge cut off in a straight line (the Downloads card)."
 },
 {
  "date": "2026-12-18",
  "version": "1.134.10",
  "kind": "fix",
  "area": "tabs",
  "title": "A tab's memory shows what Chromium measured, not 0 MB",
  "note": "The tab's hover card and the task manager read Chromium's task manager through `task_manager_get`, which makes a new observer on every call. Chromium measures a task's memory only while something observes it, the first reading comes back a moment after the observer is made, and every measurement goes when the last observer does. A handle made for one read and let go after it therefore always read 0 MB (and 0 % CPU), for every tab and process."
 },
 {
  "date": "2026-12-18",
  "version": "1.134.9",
  "kind": "new",
  "area": "tabs",
  "title": "The two tabs of a split view stay side by side, move as one, and can swap sides",
  "note": "A split view was only a pair of ids: the two tabs could stand anywhere in the strip, a tab opened after the left one landed between them, and a drag of one carried only that one. The pair is now two tabs next to each other, the left pane's tab first, in one group:"
 },
 {
  "date": "2026-12-18",
  "version": "1.134.8",
  "kind": "fix",
  "area": "toolbar",
  "title": "The shields' and extensions' menus find their buttons past the profile's line",
  "note": "The menus of the extensions' and shields' buttons hang from where those buttons are, which placement() worked out from a fixed stride at the row's end. The line before the profile's button (1.134.5) put them 11 px farther from the menu button, so their cards would have hung 11 px to the right of their buttons, and the part of the row counted as the buttons' own would have stopped short. Both now add the room of the line, from `profile_line`; the offsets are worked out by `end_offset`, with a test."
 },
 {
  "date": "2026-12-18",
  "version": "1.134.7",
  "kind": "fix",
  "area": "popup",
  "title": "The forms of the popups are laid out like a sheet's, with the design tokens",
  "note": "New Workspace, Rename Workspace, Tab Group, Pin a Favorite, Add a Shortcut, Name Window, New Bookmark and the bookmark editor were a menu: a menu's title, a field with its own raw measures, and a menu row with a tick as the button. They are now a form: the title level with the card's close button, each line with its name over it (design-ui's Labeled and Field, the same as Settings' fields, with a ring that turns ink while the line has the keyboard), and Cancel and the action as buttons with a dropdown's corners. The action waits until the line it needs has something in it; a window's name may be taken off, a bookmark may go without a name."
 },
 {
  "date": "2026-12-18",
  "version": "1.134.6",
  "kind": "fix",
  "area": "ui",
  "title": "Buttons are rounded rectangles like the dropdowns, never pills",
  "note": "Astryx buttons share their corners with the dropdowns (12 at the height of a field). design-ui's Button, IconButton, LinkPill and choice Chip, and the buttons of the desktop and Full Agent screens that were drawn fully round (the profile card's Sign in to Sid, Manage and sync chip, the ask panel's and the composer's buttons, the run panel's, the profile picker's, the start page's, the tab overview's, the downloads list's, the proxy chip and the others), now take `radius::button(height)`: a third of the height, from 8 to 12. A choice among a few (`segments`) keeps a field's corners with its tiles a padding less."
 },
 {
  "date": "2026-12-18",
  "version": "1.134.5",
  "kind": "fix",
  "area": "toolbar",
  "title": "A line sets the profile's button apart, and the button is as tall as its neighbours",
  "note": "The profile's button stood against the shields' button with nothing between them, and its mark (28 across, with a 2 px ring and a pale one out to 3.5) was 35 px tall beside buttons of 32. A line now stands before it, as the one after the agent's button does, and its room is counted in the row's width and in where the downloads' list hangs from. The mark is 24 across with a 2 px ring and a 2 px pale one, which makes the button 32 across and as tall as the ones beside it."
 },
 {
  "date": "2026-12-18",
  "version": "1.134.4",
  "kind": "fix",
  "area": "chrome",
  "title": "The close button of an inactive tab is always readable, and the new-tab button sits evenly",
  "note": "The hover wash GPUI draws applies only at paint, so the old group_hover padding on an inactive tab's title never moved the title off the close button, and a long title ran under it. The close button now has a veil behind it (a solid patch in the tab's own ground, with a short fade into the title) and a chip of its own, both shown with the tab's hover."
 },
 {
  "date": "2026-12-18",
  "version": "1.134.3",
  "kind": "fix",
  "area": "chrome",
  "title": "The ⋮ menu stays on the screen and under its button, and loses two rows",
  "note": ""
 },
 {
  "date": "2026-12-18",
  "version": "1.134.2",
  "kind": "fix",
  "area": "chrome",
  "title": "The strip's end keeps the canvas's 8 px, and the frame above the row moves the window",
  "note": ""
 },
 {
  "date": "2026-12-18",
  "version": "1.134.1",
  "kind": "fix",
  "area": "chrome",
  "title": "The bookmark of the page in front is lifted, and the sidebar's first rows stand where the canvas puts them",
  "note": ""
 },
 {
  "date": "2026-12-18",
  "version": "1.134.0",
  "kind": "new",
  "area": "chrome",
  "title": "The menus of the tabs are drawn by the window, and the menu has its Theme row",
  "note": "Right click on a tab, on a group's label or on the strip no longer asks the system for a menu (NSMenu, which runs its own event loop inside the click and is the suspect for the reported quit on a right click in the strip, whose logs show only clean quits): `Popup::drawn_by_window` sends them to the window's own context menu, which is drawn as the canvas draws its `.pop` menus: 240 wide, the tab's (or group's) name over the rows, rows of 34 with an icon in a column of 16 (`native/glyphs.rs` finds it from the row's English title; a row without one keeps the column empty), a chosen row ticked, the keys at the end, a submenu opened in place under its row, a hairline between groups, and closing the tab in red. The menus of the page, the address, the bookmarks and the rest stay the system's on macOS."
 },
 {
  "date": "2026-12-18",
  "version": "1.133.0",
  "kind": "new",
  "area": "chrome",
  "title": "The top of the window follows the canvas's newest horizontal tabs",
  "note": "Re-measured from the Astryx canvas (the horizontal board at 1440 x 900, version 1797615950-7811, light theme), which had moved on from what 1.131.1 drew:"
 },
 {
  "date": "2026-12-18",
  "version": "1.132.0",
  "kind": "new",
  "area": "chrome",
  "title": "The agent's panel on the right is as tall as the window",
  "note": "The panel stood under the strip of tabs and the toolbar, as high as the page. It now stands the window's whole height, beside them, and they leave it the room it takes: the strip, the toolbar, the bars and the page are as wide as the window less the sidebar of tabs and the panel, and the toolbar's menus hang from its new right edge. The panel on the left stays under them, beside the page, since the window's buttons are there."
 },
 {
  "date": "2026-12-18",
  "version": "1.131.1",
  "kind": "fix",
  "area": "chrome",
  "title": "The strip of tabs is 46 px tall as in the canvas, with the pinned tabs in a zone of their own",
  "note": "The strip was as tall as the window's buttons made it (50 px on this system), which pushed every tab and button of it off the canvas's line. It is now the canvas's 46 px and the buttons are put in the middle of it (window_buttons::position_in), as far as the title bar lets them."
 },
 {
  "date": "2026-12-18",
  "version": "1.131.0",
  "kind": "new",
  "area": "chrome",
  "title": "The menus and popups are drawn as the Astryx canvas draws them",
  "note": "The card of every popup is the canvas's (its radius, its ring and its two shadows, an enter that fades), drawn on an unclipped shadow so a scrolling card keeps it. The browser menu keeps every entry it had and takes the canvas's profile row, groups, zoom and layout rows; the extensions popup, the toolbar's right cluster, the search of tabs (now under its button, with the canvas's actions, field and two folding lists), the foot of the sidebar and the profile card follow the canvas's measures. A menu of the tab bar writes when it opened and how it ended to the diagnostics log."
 },
 {
  "date": "2026-12-18",
  "version": "1.130.2",
  "kind": "new",
  "area": "diagnostics",
  "title": "A panic and an exit nobody asked for are written to panic.log",
  "note": "Sid is started from the Finder, so a panic's message and stack went to a standard error that nobody reads. The panic hook writes them, with the thread, to panic.log in Sid's data folder (capped at 512 KB), and an exit handler writes the call stack of an exit that Sid was not asked for, or the line of the code that asked for the quit."
 },
 {
  "date": "2026-12-18",
  "version": "1.130.1",
  "kind": "new",
  "area": "chrome",
  "title": "The tab's drag ghost and its hover card are drawn as the canvas draws them",
  "note": "What follows the pointer while tabs are dragged, and the card a tab shows when the pointer rests on it, still had the old look (an outlined plate with the old lift). Both take the design tokens now: the canvas's card, its soft or pop shadow, rounded 16 for the hover card and 10 for the ghost, ink text, and the count on the ghost in the primary ink."
 },
 {
  "date": "2026-12-18",
  "version": "1.130.0",
  "kind": "new",
  "area": "full-agent",
  "title": "Full Agent is drawn as the Astryx canvas draws it",
  "note": "Full Agent's screen follows the canvas's Full Agent board: the rail of the day at the left (268 wide, from 1040 up), the header, the wires of what the mission shown uses, the page (the mission's tab, or the desk), the row of missions, and the agent's panel at the right (420 wide) with the person above it. The window's look decides the theme and the ground (AgentHome::set_look)."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "agent",
  "title": "The agent's panel is drawn as the Astryx canvas draws it",
  "note": "The panel now stands under the toolbar, beside the page and as high as it, as the canvas has it: the strip of tabs and the toolbar run over it. It is a white 400 px card with a hairline and the canvas's soft shadow, in a box that keeps 8 px round it so that the shadow is not cut off as the panel slides in."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "chrome",
  "title": "The vertical tabs are drawn as the Astryx canvas draws them",
  "note": "The expanded sidebar (260 px) now starts at the top of the window, as the canvas's vertical board has it: the window's buttons, the Tab actions button and back, forward and reload in its first row, the address as a rounded pill, the favorites as four tiles to a line, the space's header with its options, tab rows with the close button only on hover, folders, the Tidy and New Tab rows, the agent's card, what plays, and a foot with the history, the bookmarks and the spaces. The top of the page column is a small row with the bookmark chips, All bookmarks and the buttons (BarLayout::Side)."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "chrome",
  "title": "The strip of tabs and the toolbar are drawn as the Astryx canvas draws them",
  "note": "The chrome's colours are now the canvas's (cream and ink): `lively::Palette` is made from the design tokens, the window's frame is the space's own colour (or the profile's tint, or a private window's), and the plane under the toolbar and the page is the frame mixed toward white."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "The HTML Settings is retired; every page of Settings is drawn in GPUI",
  "note": "Every section and every page inside Settings (the list of downloads, tabs, runs, the system pages, the diagnostics) has been drawn in GPUI since the earlier phases, so the HTML renderer that hosted them is gone with what only it used."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "fix",
  "area": "settings",
  "title": "Opening Settings no longer freezes the window",
  "note": "Settings drawn in GPUI is drawn while the pages' lock is held (`Pages::with_snapshot`), and You and the Agent (the section Settings opens on), the search over every section, and Graphics and Media codecs each asked the pages for something that took the same lock again. The lock is not reentrant, so the window's thread waited for itself for good (macOS: \"SID hang\", the main thread in `Pages::agent_now`)."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "The list of downloads is drawn in GPUI, and a finished file is dragged out of it",
  "note": "The downloads of this session (`sid://settings/downloads/history`) are drawn in GPUI from what the engine keeps: each with how far it got and the buttons its state calls for (keep or discard one held for an answer, pause or resume and cancel, retry, open, show in its folder, always open its type behind a sheet that asks). The page is drawn again twice a second while one is under way, and once more when the last one stops."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "The pages under System are drawn in GPUI, and the page of the engine's answers stands behind them",
  "note": "What this build is, the open tabs, the task manager, the preferences, the policy, the agent's runs, the notices, a site a policy blocked, a frame Chromium makes, a Chromium address Sid has no page for, Graphics, Media codecs and Dino are drawn in GPUI over their addresses. `Shown` says what the window draws of Settings: a section of the list, or one of these pages (`Detail`), which marks the section it belongs to."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "The search finds single rows in GPUI, as the page's did",
  "note": "What is typed in Settings' search now finds the rows of every section, not only the sections: the results replace the section while something is typed, each section with the rows that have all the words (or, when none does, found by its name and words, with its first rows and a way to it), each leading to its section with that row lit (?find=) and the page scrolled to it. Return goes to the first result. The rows are those the sections draw, collected as they are made (seen.rs), so a row is searchable as soon as it exists in its section, in either language; the sections are drawn by name from sections.rs, for the page and for the search alike. The list on the left now also matches a section's words in Korean, as the page's did."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "fix",
  "area": "settings",
  "title": "Settings opens in GPUI, also by Chrome's names for its sections",
  "note": "Cmd+, and the Settings menu item open sid://settings, which was still the page's own: it showed the HTML You and the Agent until a section was chosen. The bare address is now You and the Agent drawn in GPUI, and the other names the page knows sections by (passwords, payments, addresses, searchEngines, clearBrowserData, fonts, people, site-settings, content/all) are those sections drawn in GPUI too. The page's own pages stay the page's (system/*, help/credits, downloads/history)."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "History and Bookmarks drawn in GPUI",
  "note": "The library's History and Bookmarks are drawn in GPUI. History: clearing it behind a question (and straight away on its own address, history/clear, with the way back), the index of page text (turning it on, pausing or resuming it, the sites kept out of it, and clearing it behind a question), asking Sid about the history, and the pages day by day under the page's own day headings, narrowed by every word typed (starting from the address's ?q=). Bookmarks: exporting them, their folders (a folder made at the top or inside one, renamed, or deleted behind a question, in sheets), a bookmark given a new name and address or moved to another folder (in sheets), and every bookmark narrowed by what is typed. Their changes are the page's."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "Collections drawn in GPUI",
  "note": "Collections is drawn in GPUI: making a collection, every collection written to a file (Markdown, HTML, CSV) or copied, and each collection under its name with its items: pages, quoted text set off by a bar, and pictures by their address, each with its note and where it came from. A collection can be renamed or exported in a sheet, moved up or down, dragged by its name to another place, and deleted behind a question; an item's title leads to its page, and it can be edited (title, note, the collection it is in) in a sheet, shared, moved by its arrows or by dragging it within its collection, and removed. Its changes are the page's (collection-*)."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "Connected Apps drawn in GPUI",
  "note": "Connected Apps is drawn in GPUI: how many apps Sid's agent can use, the apps narrowed by what is typed and by their kind (the chips lead to the page's own ?show= addresses), each section's sign-in and its apps with their tile, state and what can be done (Sign in, Connect, the agent let use them or not, Disconnect on a second press), and the MCP servers added by their address: each to turn on or off, refresh, remove on a second press and run a tool of in a sheet, and adding one over HTTP or as a local program in a sheet (the bearer token is masked). Its changes are the page's (connect-*, service-mcp-*), so a sign-in still opens in a tab."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "About, Extensions, Highlights and Lasso drawn in GPUI",
  "note": "Four more sections of Settings are drawn in GPUI. About Sid: its icon, name, words and version as the page shows them, checking for updates by hand and once a day, how updates are signed, going back to the version kept before, the versions of Chromium and CEF, and the ways to the media codecs and the open source licenses (the credits stay the page's own). Extensions: the Chrome runtime that runs them, the store, the manager and their shortcuts, and each installed extension with what it may do, Pin or Unpin and Details. Highlights: every highlight exported or copied, and each page's highlights in their colour with note and day, to go to, edit (note and colour, in a sheet) or delete, and a page's all deleted behind a question. Lasso: text and lasso selection, the hotkey, each mode's shortcuts added or edited in a sheet, the default shortcuts put back behind a question, and the Ask Sid prompts shown on asking."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "Web Apps, Command Line, Diary and Plugins drawn in GPUI",
  "note": "Four more sections of Settings are drawn in GPUI. Web Apps: adding a site as an app, each app to open, rename in a sheet, give a shortcut or remove behind a question, and where its links go. Command Line: the sid command with installing it and what it does, and the other programs that may use Sid (letting them, those using it now with Stop, those allowed for good with Remove, and the MCP entry to copy). Diary: the way to each run's steps, and each day of orders with its summary, the orders as they were given shown on asking, and deleting the day behind a question. Plugins & MCPs: the Skills and MCPs tabs, each skill to read in a sheet or turn on or off, an imported one to remove, importing one, and the way to the MCP servers in Connected Apps. Changes are the page's keys (webapp-add, control-enabled, diary-delete, agent-skill and the rest)."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "Memory Vault drawn in GPUI",
  "note": "Memory Vault joins the sections Settings draws in GPUI, which ends phase 4. The memories: the switch that lets Sid keep them by itself, adding one with its kind, and each by kind with where it came from, to edit in a sheet (which pins it), pin or unpin, or delete behind a question. The vault, drawn from the state the window hands its pages: its notice, Import (files, a folder, or another profile's vault asked first), Add note and Analyze, what it is doing with its bar and Stop, its report, the question that waits for a yes; and the list of folders, files and notes, searched as typed, files dropped on it imported, each file with its star, its lock, its memo and more (open, show, analyze again, remove), each note to edit (a private note's value kept in the Keychain and sent only when typed again) or remove, and a folder removed with all in it."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "You and the Agent drawn in GPUI",
  "note": "You and the Agent joins the sections Settings draws in GPUI: the switch of every AI feature and what each is set to; the model key (the provider it is for, checked and kept from a masked field, removed behind a question, what the last check came to, its .env shown, where keys come from); a Claude or ChatGPT plan to use or stop; each job's model with a picker of the models OpenRouter lists (searched as typed, narrowed to those that read images, fetched again on asking, with a plan's efforts) and the way back to its fallback; the checks, the model server and web search as typed; the runs' folder; and the agent panel. Below them, the scheduled tasks and reminders (the actions waiting for approval, each task's Run now, Pause or Resume, Edit in a sheet with its name, prompt, sites, how often, time, days and date, Delete, and the recent runs) and the recorded routines (import pasted text, replay, turn into a prompt, export with Copy, rename, delete)."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "Sid Account drawn in GPUI, in each of its states",
  "note": "Sid Account joins the sections Settings draws in GPUI, in every state the page has: for a guest or turned off by the organization; contacting the server or failed, with the failure in the page's words; signed in (the account and its server, signing out here or everywhere behind a question, the recovery key, changing the password and deleting the account in sheets with masked fields, linking Google or Microsoft, the devices with removing one, the tabs sent to this one, and encrypted sync: everything or each kind, its status and Sync now, extensions to install, and the tabs open on other devices); a deletion asked for on the website; other devices asking for the key, with the codes to compare; finishing a sign-in (the code, unlocking with the recovery key or the password, starting over); making the account; and signed out, with Continue with Google and the profile's own rows. Changes are the page's keys (account-sign-out, account-google-create and the rest)."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "Sign-in, and Payment Methods and Addresses, drawn in GPUI",
  "note": "Sign-in joins the sections Settings draws in GPUI: filling and offering to save sign-ins, the passwords to change, each saved sign-in with its password copied or shown and its code copied, adding or editing one in a sheet (site, username, password, the verification code's setup key), removing one behind a question, and the breach check, importing and exporting passwords, passkeys and refreshing the list. Payment Methods and Addresses are drawn the same way: filling cards and addresses, each saved one to edit or remove, and adding one in a sheet with the fields its kind takes. Changes are the page's (private-save, private-delete, password-copy and the rest)."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "Key Vault drawn in GPUI",
  "note": "Key Vault joins the sections Settings draws in GPUI: the vault and what it is for, adding a key in a sheet (its name, kind, sites, when it is asked about, and the values its kind takes), and each key with what it is, where it is used, when it is asked about and how often it was used, to edit (its sites and asking, in a sheet) or delete behind the page's question."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "Profiles drawn in GPUI, with the archive's sheet",
  "note": "Profiles joins the sections Settings draws in GPUI: syncing and moving the profile's data in an encrypted archive (a sheet of three forms: sync with WebDAV, export, import with merge or replace, each with the archive's passphrase), each profile with its mark (the toolbar's own) and what is said of it, with Open and Edit, adding a profile, and the Profiles window and importing from other browsers."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "Tor Window and Reset Settings drawn in GPUI",
  "note": "Tor Window joins the sections Settings draws in GPUI: opening a Tor window, how Tor is (starting, connecting with its bar in Tor's purple and the step it is at, connected, or failed with Try again), what the Tor Project's check said with Check again, the Tor program on this computer and downloading the Tor Expert Bundle behind the page's question, then what a Tor window does, how to tell that Tor works, and where Tor comes from with the signing key's fingerprint. Reset Settings is its one row and the question before the profile's settings go back to their defaults."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "Site Settings drawn in GPUI, with each site's own page",
  "note": "Site Settings joins the sections Settings draws in GPUI: the profile whose choices these are, the camera and the microphone (System Settings), autoplay, what pages may do on every site (and PDFs), what a site that asks is answered, the form that gives a site a choice of its own with the sites that have one, forgetting them all, the sites zoomed on their own, and every site of the profile narrowed as a search is typed. A site's own page (sid://settings/content/site?origin=…) is drawn too: what it may do, its zoom, and clearing its data or choices, each behind a question."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "Privacy and Security drawn in GPUI",
  "note": "Privacy and Security joins the sections Settings draws in GPUI, all of what the page has: the safety check with the button that puts each check right; the blocker of ads and trackers with its lists, the sites it spares and its report (shares of requests, the last 14 days as bars, the hosts stopped most, a question before clearing it); stealth mode; crash reports (consent, what is sent, the reports waiting, the server); email aliases and IP protection with their servers; clearing browsing data (boxes to tick, a time range, the question before it is cleared); third- party cookies with the sites allowed them; and the rest in one card: secure DNS, HTTPS, dangerous sites with their lists and Google Web Risk, the private windows' lock, the browser's identity, the time zone pages see, fingerprint protection, deleting data when Sid quits, Do Not Track, and the ways to certificates, Site Settings, an incognito window and the history."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "Search Engine drawn in GPUI, with the site search sheet",
  "note": "Search Engine joins the sections Settings draws in GPUI: the engine the address bar searches with (Sid's, or a site search made the default), the one private windows search with, suggestions, the site searches with Sid's own shortcuts (@tabs, @bookmarks, @history) as links, each site search to make the default, edit or delete, the question before they are put back as Sid starts with them, and the shortcuts found on sites visited, to activate or dismiss. A site search is edited or added in a sheet with its name, shortcut and address, sent as the page's form is (site-search with title, keyword, value and the original shortcut)."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "Appearance drawn in GPUI, with the theme's swatches and tint pad",
  "note": "Appearance joins the sections Settings draws in GPUI: the theme (the presets as swatches, the pad where the tint's colours are placed, and the system's, light or dark), pages drawn dark, the toolbar's buttons, the tabs' place, the home button and page, the bookmarks bar, the side panel's side, the tab's preview card, full addresses, and the sizes and fonts of pages, each font with a line drawn in it. Its changes are the page's keys (theme-preset, theme-tint, theme, force-dark, home-url, font-size, zoom, standard-font and the rest)."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "fix",
  "area": "settings",
  "title": "The list of sections moves Settings drawn in GPUI even when its tab has no page",
  "note": "A press on a section in the list did nothing once Settings had been opened straight onto a section drawn in GPUI, as a tab restored with the session is. Such a tab never shows its page, so the engine never made one, and the section's load went to no page and was dropped."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "design",
  "title": "Design-ui, the reusable parts drawn from the tokens; cards keep wrapped text, switches slide",
  "note": "Settings cut the second line of a wrapped row and its switches jumped. Both came from the parts being drawn ad hoc in Settings rather than from one core."
 },
 {
  "date": "2026-12-18",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "Accessibility drawn in GPUI, with the shortcut recorder",
  "note": "Accessibility joins the sections Settings draws in GPUI: caret browsing, the focus ring, less motion, Ask Sid from any app (macOS, agent on), the keyboard shortcuts as keycaps with Change and Reset all, and the computer's own accessibility panes."
 },
 {
  "date": "2026-12-18",
  "version": "1.104.0",
  "kind": "new",
  "area": "design",
  "title": "Figtree comes with Sid, and Settings is drawn in it",
  "note": "Set beside the design canvas, Settings drawn in GPUI was in the system's face: Figtree was not installed on the Mac, and GPUI draws a family it cannot find in Helvetica, so the tokens chose the system's face. Now Figtree's regular, medium, semibold and bold faces come with Sid, as its designers publish them (github.com/erikdkennedy/figtree, `fonts/ttf/`, unchanged; SHA-256 of Regular 448d74e7…), under the SIL Open Font License, whose text is beside them (`crates/design-tokens/fonts/OFL.txt`)."
 },
 {
  "date": "2026-12-18",
  "version": "1.103.1",
  "kind": "fix",
  "area": "settings",
  "title": "GPUI Settings closer to the canvas: its icons, and links as pills",
  "note": "Set side by side with the design canvas, Settings drawn in GPUI differed in more than its face:"
 },
 {
  "date": "2026-12-18",
  "version": "1.103.0",
  "kind": "new",
  "area": "settings",
  "title": "Start Page and Tabs in GPUI, with a sheet that asks first",
  "note": "Settings > Start Page and Tabs is drawn in GPUI with the page's rows, words and changes: what the start page shows, how many rows of shortcuts, asking the agent from it, its colorway and motion, what a new tab opens and its address. Reset shortcuts asks first, as the page's does: a sheet titled with the button, its question, Cancel, and Reset, which closes it once taken (`wire::confirm_sheet`). The page's second name for the section, tabs, leads to it too."
 },
 {
  "date": "2026-12-18",
  "version": "1.102.0",
  "kind": "new",
  "area": "settings",
  "title": "On Startup, Performance and Languages in GPUI, with fields and sheets",
  "note": "Three more sections of Settings are drawn in GPUI with the page's rows, words and changes: On Startup (what opens when Sid starts, the pages it opens, asking before quitting), Performance (sites kept active, Memory Saver, tabs nobody looks at, the resource limits with the custom network and the cap on script memory, Energy Saver, preloading) and Languages (Sid's language, the languages you read, the agent's answers, Google Translate, spell check). The page's second name for On Startup leads to it too."
 },
 {
  "date": "2026-12-18",
  "version": "1.101.0",
  "kind": "new",
  "area": "settings",
  "title": "System, Default Browser and Mouse Gestures in GPUI, with chips and menus",
  "note": "Three more sections of Settings are drawn in GPUI on the design tokens, with the page's rows, words and changes: System (Sid in the background, graphics, the proxy, Sid's folder and log, and links to the pages that describe this build), Default Browser, and Mouse Gestures (the switch, the drag distance, what each gesture does, and holding links to preview them)."
 },
 {
  "date": "2026-12-18",
  "version": "1.100.0",
  "kind": "new",
  "area": "settings",
  "title": "Settings starts to be drawn in GPUI: its frame and Downloads, on the design tokens",
  "note": "Settings > Downloads is drawn in GPUI with crates/design-tokens, as the design canvas draws Settings: a column on the left with the title, the search and the list of sections, the one shown a card with a soft shadow; the section's title and line over a card of rows, each with its words on the left and its controls on the right; switches 34 by 20, ink when on, and pill buttons."
 },
 {
  "date": "2026-12-17",
  "version": "1.99.2",
  "kind": "new",
  "area": "design",
  "title": "Sid's design tokens as a Rust crate for GPUI views",
  "note": "crates/design-tokens holds the design canvas's tokens as GPUI values: `LIGHT` and `DARK` (taken with `Tokens::of(dark)`) with the surfaces, the ink levels, the hairlines and ink fills as GPUI colours with their alpha, the primary button, the switch, the accents with their dots and washes, and the shadows as layers that `shadow()` turns into GPUI's. What both themes share is beside them: corners, motion (the canvas's curve as an easing for GPUI's animations), the focus ring, the switch's sizes, the type scale, and the agent mark's colours."
 },
 {
  "date": "2026-12-17",
  "version": "1.99.0",
  "kind": "new",
  "area": "settings",
  "title": "Settings in the canvas's design, on Sid's design tokens",
  "note": "settings.css names the values of tokens.css instead of its own, and has no dark block: the tokens hold both themes. Its variable names stay, so the rest of Settings' style follows them. The page is drawn as the design canvas draws it:"
 },
 {
  "date": "2026-12-17",
  "version": "1.98.2",
  "kind": "new",
  "area": "design",
  "title": "Sid's design tokens from the Astryx canvas, and the frame pages' own style",
  "note": "tokens.css holds the design canvas's tokens in light and dark: surfaces, text, hairlines, ink fills, controls, accents, shadows, corners, motion, focus and type (Figtree where it is installed, the system's face where it is not). A page that takes the new look includes it before its own style; nothing does yet, Settings takes it next."
 },
 {
  "date": "2026-12-17",
  "version": "1.98.1",
  "kind": "fix",
  "area": "mcp",
  "title": "Register dynamically first, and by Sid's client document only when that fails",
  "note": "An MCP server's sign-in now registers Sid dynamically (RFC 7591) when it can, with the listener's exact address, port and all. Sid's client ID metadata document (helpmesid.com/oauth/client.json, deployed on 2026-12-18) names the listener's address with no port, which RFC 8252 lets any port match, but a server that matched it port and all would refuse the sign-in. The document is used only with a server that registers no client, or refuses to register Sid; then a client made by hand; else the server's refusal is said. The owner's choice."
 },
 {
  "date": "2026-12-17",
  "version": "1.98.0",
  "kind": "new",
  "area": "google",
  "title": "The Google OAuth connection is gone; Google's apps use the browser's sign-in",
  "note": "Settings > Connected Apps no longer has the \"Google API access\" row: Sid reads Gmail, Calendar, Drive, Docs, Sheets, Slides and Contacts with the browser's own sign-in, so it needs no OAuth client of its own for them, and no Google verification. Gone with the row: its actions, the Gmail client and its sign-in, the Gmail and Sheets data reads, the runs' two OAuth tools (the harness no longer offers them, bdcb8cd), and the tab browser's Sheets provider (the sheets skill writes in Sheets' own editor out of sight, as it did with no provider). An account connected that way is revoked at Google and forgotten the first time a window of this build opens its private store."
 },
 {
  "date": "2026-12-17",
  "version": "1.97.0",
  "kind": "new",
  "area": "today",
  "title": "The Today rail reads the calendars with the browser's sign-in",
  "note": "The Full Agent's Today rail no longer reads Google Calendar through the OAuth connection. The harness reads the next two days of each Google account signed in to the profile, through the calendar skill with no page (sid_harness::connect::agenda, harness e2ca17c and bbe771d), on a thread of its own; the window answers its requests with the profile's storage, as it does for Connected Apps' check (session_port, which any such job now uses). Nothing is read while the person has the calendar skill off. The OAuth calendar read is gone."
 },
 {
  "date": "2026-12-17",
  "version": "1.96.0",
  "kind": "new",
  "area": "agent",
  "title": "Runs weigh a catalog app's tool hints, through the harness",
  "note": "The servers a run is given now carry their address and each tool's readOnlyHint and destructiveHint, so the harness (725a9d6) can tell a catalog app's server from one added by its address: a catalog app's read goes unasked, its change is asked about once a task, and an app that moves money, or a server added by its address, is asked about each call. The router reads a line for each server."
 },
 {
  "date": "2026-12-17",
  "version": "1.95.0",
  "kind": "new",
  "area": "connected-apps",
  "title": "Connect apps through their own MCP servers from a catalog",
  "note": "Connected Apps has a part for the harness's catalog (6b5ee10): sixteen apps reached through their own MCP servers. One not connected has Connect, which adds its server and signs in to it the way it asks (the sign-in of 1.94.0, in a tab); one connected has the switch that lets runs use it, and Disconnect, which takes the server away and revokes its sign-in. The servers added by their address are listed below as Your servers, with the forms that add one: Plugins & MCPs now points here for them."
 },
 {
  "date": "2026-12-17",
  "version": "1.94.0",
  "kind": "new",
  "area": "mcp",
  "title": "Sign in to an MCP server with OAuth, as MCP's authorization says",
  "note": "A server added by its address with no key is asked whether it wants a sign-in. One that answers 401 names where its sign-in is: Sid reads its protected-resource metadata (RFC 9728) and its authorization server's metadata (RFC 8414, or OpenID's), in the order of MCP's authorization (2025-11-25), and uses only a sign-in that says it does PKCE with S256. Sid registers with it by its client ID metadata document when the server takes one and the document is on Sid's website, else dynamically (RFC 7591), else with a client registered by hand. The server's sign-in page opens in a Sid tab, with PKCE, a state and the server as the resource (RFC 8707); the code comes back to Sid's listener on this computer, as Google's sign-in does, so it never leaves the Mac. The grant is kept with the server in the private store; a call renews an access token that runs out, and once more on a 401, and keeps the renewed one; removing the server revokes the grant. Each tool's readOnlyHint and destructiveHint are kept for the harness."
 },
 {
  "date": "2026-12-17",
  "version": "1.93.0",
  "kind": "new",
  "area": "connected-apps",
  "title": "Google Calendar, Drive and Slides join Google's apps",
  "note": "Connected Apps lists the three new Google skills of the harness (93e8f71) with the other Google apps, connected by the same Google sign-in, with their lines in Korean."
 },
 {
  "date": "2026-12-17",
  "version": "1.92.0",
  "kind": "new",
  "area": "connected-apps",
  "title": "Settings lists the apps Sid is signed in to, and signs in from there",
  "note": "Settings > Connected Apps now opens with every app the agent can use through the browser's own sign-in: Google's apps together (Gmail, Docs, Sheets, Contacts, YouTube) with the accounts signed in, then Slack, X and Notion. Each says Connected (and for whom, where Google's list of accounts or Notion's workspaces name it) or Not signed in; Sign in opens the site's own sign-in in a tab, and the page checks again as that tab moves on or closes. The switch lets the agent use the app or not, kept in the preferences as Plugins & MCPs keeps skills."
 },
 {
  "date": "2026-12-17",
  "version": "1.91.0",
  "kind": "new",
  "area": "keys",
  "title": "Settings has a Key Vault, and the harness keeps the diary and Memory Vault",
  "note": "docs/diary-memory-keys.md §3 and §6 (R, K3), on sid-harness 4f77486 (the keeper, the Key Vault's tools, the gate, requests and painting over), through the sibling patch."
 },
 {
  "date": "2026-12-17",
  "version": "1.90.0",
  "kind": "new",
  "area": "memory",
  "title": "The Memory Vault keeps memories by itself, and runs keep to them",
  "note": "docs/diary-memory-keys.md §5 (M3), on sid-harness ac2f4c0 (memories), f892684 (the writer), 703e75c (the memory line and Undo) and fc21b08 (answer_sent), through the sibling patch."
 },
 {
  "date": "2026-12-17",
  "version": "1.89.0",
  "kind": "new",
  "area": "diary",
  "title": "The Diary keeps the person's orders and a summary of each day",
  "note": "docs/diary-memory-keys.md §4 (D2), on sid-harness a86d418 (the diary and Effects::order), built through the sibling patch."
 },
 {
  "date": "2026-12-17",
  "version": "1.88.2",
  "kind": "fix",
  "area": "engine",
  "title": "The engine runs on half a second before CefShutdown",
  "note": "Three crash dumps of 12-16 (15:58, 16:44, 20:01) are a use-after-free inside CefShutdown: ProfileManager tears the profile down, its BrowserManagerService::Shutdown deletes a Chromium Browser that is still there, and that Browser's features (~TabDragServiceImpl in the dump read with the engine's symbols) touch memory the profile had freed."
 },
 {
  "date": "2026-12-17",
  "version": "1.88.1",
  "kind": "fix",
  "area": "engine",
  "title": "The occlusion checker is really stopped before CefShutdown",
  "note": "The occlusion-checker fix of 1.53.7 (3794f55) never took hold. Chromium's +[WebContentsOcclusionCheckerMac sharedOcclusionChecker] returns the address of the variable that holds the checker (`^@16@0:8` in CEF 158), not the checker. occlusion.rs passed that address to removeObserver: and cancelPreviousPerformRequestsWithTarget:, so nothing was stopped: 7 of the 13 crash dumps of 12-16 were still -[WebContentsOcclusionCheckerMac performOcclusionStateUpdates] reading the content client CefShutdown had freed, while Sid's AppKit loop ran its last turns at quit."
 },
 {
  "date": "2026-12-16",
  "version": "1.88.0",
  "kind": "new",
  "area": "",
  "title": "A link in an answer opens in a tab of its own, in the Agent panel and Full Agent",
  "note": "A link in an answer was drawn as a link and went nowhere. Each block of an answer's words now has its links' boxes, one for each line a link is on, taken from the words' own layout (markdown::Links): a pointing hand over them, and a press let go of where it began opens the link. A press that moves is a drag over the words and opens nothing, so the panel's selection works over links as it does over the rest. The panel opens the link with open_url, in a tab of its own, as its Sources do; Full Agent asks the window with LiveRequest::OpenLink. Only a link to a web page or a mail opens: an answer is written by a model, and a javascript: or file: link is drawn but goes nowhere."
 },
 {
  "date": "2026-12-16",
  "version": "1.87.0",
  "kind": "new",
  "area": "",
  "title": "Answers are drawn as the Markdown they are written in, in the Agent panel and Full Agent",
  "note": "Sid's answers come in Markdown, and both views drew them line by line as plain text, marks and all: `**$68.99**` showed its asterisks. agent-home now reads an answer with pulldown-cmark (0.13, the parser alone) into blocks (paragraphs, headings, list items with their markers and depth, quotes, code, rules, tables), each with the spans that are strong, emphasised, struck through, code or a link, and draws them in the view's own colours (markdown::draw). gpui takes highlights that follow one another, so overlapping spans, and the panel's selection over them, are laid into runs first (markdown::layered)."
 },
 {
  "date": "2026-12-16",
  "version": "1.86.2",
  "kind": "new",
  "area": "",
  "title": "Files dropped on Full Agent open in tabs, and the browser shows them",
  "note": "Full Agent drew no place that took a drop, so a file dragged onto it went nowhere. The window now holds Full Agent in a part that takes dropped files and opens them as it does on the browser's own parts (open_dropped_files): each in a tab after the one in front, the first shown, with the browser switched in. A headless test drops files on the board, the top bar, its buttons and the composer, and each drop reaches the window around Full Agent."
 },
 {
  "date": "2026-12-16",
  "version": "1.86.1",
  "kind": "fix",
  "area": "",
  "title": "Full Agent's top bar moves the window again on a Mac",
  "note": "The browser window tells macOS not to move it by what is pressed in it, and moves itself by its handles (window/drag.rs). Full Agent's top bar only marked its empty places with window_control_area(Drag), which gpui reads on Windows alone, so on a Mac nothing in Full Agent moved the window. Its empty places and Sid's name now call the window's own press (drag::press), handed in with AgentHome::moves_window: dragged, the window follows the pointer; pressed twice, it zooms."
 },
 {
  "date": "2026-12-16",
  "version": "1.85.2",
  "kind": "faster",
  "area": "",
  "title": "A step of Full Agent's board draws only the backdrop",
  "note": "Step 4 of docs/ui-cpu.md, for Full Agent. While a mission worked, each step of the board rebuilt the whole screen: top bar, Today, Missions, the conversation and the composer."
 },
 {
  "date": "2026-12-16",
  "version": "1.85.1",
  "kind": "faster",
  "area": "",
  "title": "The browser view is kept between frames while only its rings turn",
  "note": "Step 4 of docs/ui-cpu.md, for the browser window. Each frame of a ring that turned rebuilt the whole window (tabs, toolbar, bars, agent panel, page area): BrowserWindow drew it all as one view."
 },
 {
  "date": "2026-12-16",
  "version": "1.85.0",
  "kind": "new",
  "area": "",
  "title": "A loading tab shows its site's icon with the ring round it, as in Chrome",
  "note": "Step 3 of docs/ui-cpu.md. A loading tab showed only a ring until the page had loaded, even when Sid had the site's icon."
 },
 {
  "date": "2026-12-16",
  "version": "1.84.3",
  "kind": "faster",
  "area": "",
  "title": "Full Agent stands still with nothing at work, and keeps the board's strokes",
  "note": "Steps 1 and 2 of docs/ui-cpu.md, for Full Agent. With nothing at work the view was drawn 30 times a second forever (Sid's breath, the drift of the ground, the idle ring), and while a mission worked at every refresh; each frame tessellated every trace and up to 72 segments of the ring on the CPU again."
 },
 {
  "date": "2026-12-16",
  "version": "1.84.2",
  "kind": "faster",
  "area": "",
  "title": "What turns in Sid turns 30 times a second, not at every refresh",
  "note": "Step 1 of docs/ui-cpu.md, for the rings. A ring that turned asked GPUI for a frame at every refresh of the display (120 a second on a ProMotion screen), and each frame rebuilt the whole window: one loading tab did that until its page had loaded."
 },
 {
  "date": "2026-12-16",
  "version": "1.84.1",
  "kind": "fix",
  "area": "extensions",
  "title": "OneTab no longer crashes Sid, popups stay open",
  "note": ""
 },
 {
  "date": "2026-12-16",
  "version": "1.84.0",
  "kind": "new",
  "area": "agent",
  "title": "Report verified Sheets writes, missing cells and partial delivery",
  "note": "Uses sid-harness 6a76c56 from the sibling checkout."
 },
 {
  "date": "2026-12-16",
  "version": "1.83.4",
  "kind": "fix",
  "area": "",
  "title": "A window with no pages is told to the engine once, not every tick",
  "note": "1.83.3 told an empty window's layout (only the start page) and then forgot it, so it was told again every 10 ms, with a diagnostics line each time. The empty layout is remembered like any other."
 },
 {
  "date": "2026-12-16",
  "version": "1.83.3",
  "kind": "fix",
  "area": "",
  "title": "The window layout reaches the engine, a press waits once, the toolbar redraws cheaply",
  "note": "Three faults of 1.83.0-1.83.2 that the owner saw:"
 },
 {
  "date": "2026-12-16",
  "version": "1.83.2",
  "kind": "faster",
  "area": "",
  "title": "Sid wakes when there is work instead of 200 times a second",
  "note": "An idle Sid kept 10-15% of a core: the application loop ran CEF's work every 10 ms whether CEF had any, and each window ticked every 10 ms."
 },
 {
  "date": "2026-12-16",
  "version": "1.83.1",
  "kind": "fix",
  "area": "extensions",
  "title": "A button press waits for the window's unopened tabs",
  "note": "OneTab saved one tab of a window with three: Sid makes a tab's page only when the tab is first opened, and an extension sees a tab only while it has one, so after a restart the restored tabs were not there for it. Chrome restores every tab as a page of its own."
 },
 {
  "date": "2026-12-16",
  "version": "1.83.0",
  "kind": "new",
  "area": "extensions",
  "title": "Sid's windows are normal windows with their tabs to extensions",
  "note": "Engine revision 5. Every page of Sid's is a browser of CEF's in a window of its own, so to Chromium's extension system each page was a popup window with one tab: OneTab saved one tab, currentWindow was the page, and no window was 'normal' (Claude looks for normal windows)."
 },
 {
  "date": "2026-12-16",
  "version": "1.82.0",
  "kind": "new",
  "area": "agent",
  "title": "Connect verified Sheets writes and export run diagnostics",
  "note": "Use sid-harness ea677c8cf8a47ea6653ca0154c8a1438357f8ecb for per-run diagnostics, reliable background research and server-verified tables. Limit native Sheets access to the explicitly connected account in the active profile."
 },
 {
  "date": "2026-12-16",
  "version": "1.81.0",
  "kind": "new",
  "area": "extensions",
  "title": "Side panels an extension opens, and extension shortcuts",
  "note": "Engine revision 4. chrome.sidePanel.open() and .close() reach Chromium's SidePanelService, which hands the panel to Chrome's window; a page of Sid's has none, so extension_side_panel.patch hands a page of CEF's to Sid with the page the extension set for that tab (sid_extension_panels.cc keeps the requests). Each window takes the requests of its own pages on its tick (Engine::take_extension_requests) and opens or closes its panel there (Engine::show_extension_panel). A button that asks for its panel opens it at the tab's page (sid_engine_extension_side_panel_path). So Claude, which opens its panel from onClicked with a per-tab page, opens in Sid."
 },
 {
  "date": "2026-12-16",
  "version": "1.80.0",
  "kind": "new",
  "area": "sync",
  "title": "Extensions' data comes from Chrome and goes between devices",
  "note": "Chrome Sync carries each extension's chrome.storage.sync to the account's other computers, which is why an authenticator's accounts show up there. Sid now does the same through its own end-to-end encrypted sync, and brings the data of the extensions of Chrome on this computer:"
 },
 {
  "date": "2026-12-16",
  "version": "1.79.0",
  "kind": "new",
  "area": "engine",
  "title": "Revision 3 reaches extensions' chrome.storage",
  "note": "Sid's engine API gains sid_engine_extension_storage_read, _write, _changes and _serial (sid_extension_storage.cc). They go through Chromium's own StorageFrontend, so a write fires the extension's storage.onChanged and the sync area's quotas apply. extension_storage_changes.patch adds one call at the top of StorageFrontend::OnSettingsChanged that records which extensions changed their sync area. engine-cef binds them (sid_engine/storage.rs, Engine::read/write_extension_storage). This is what carrying chrome.storage.sync between devices and bringing Chrome's extension data needs. check_patches.py: 20 patches apply, 99 anchors there."
 },
 {
  "date": "2026-12-16",
  "version": "",
  "kind": "fix",
  "area": "cef-build",
  "title": "The engine verify hook imports its helpers from build.py's split modules",
  "note": "The hook looked the helpers up on type(ctx).__module__, which became cefbuild_context when build.py was split, so the verify stage failed with 'no attribute main_binary' after a successful build. Tooling only, no version bump."
 },
 {
  "date": "2026-12-16",
  "version": "1.77.1",
  "kind": "fix",
  "area": "full-agent",
  "title": "The mission shown with none picked is the harness's choice, and stays",
  "note": "With no mission picked (the one shown left), the view ranked the missions itself to choose the one to show. It now shows the mission Sid's own line is about, as the harness says (`board::voice`: one that waits on the person first, the longest wait before the others), else the newest, and keeps it until the person picks another: two runs at work no longer take the conversation from each other as they move. Sid's line is worked out once when the missions are handed in, not at every frame."
 },
 {
  "date": "2026-12-16",
  "version": "1.77.0",
  "kind": "new",
  "area": "full-agent",
  "title": "The board, drawn from the harness's missions; several missions at once",
  "note": "Full Agent is rewritten as a view of the harness (docs/full-agent-harness.md §12, the owner's redesign of 2026-12-15). It keeps the three columns: Today on the left, Sid with the profile's resources round him in the middle, Missions on the right. Nothing was asked yet: Sid, his line and the composer alone."
 },
 {
  "date": "2026-12-15",
  "version": "1.76.0",
  "kind": "new",
  "area": "desktop",
  "title": "Bring Chrome's saved addresses; a clearer extensions icon",
  "note": "Chrome's \"Addresses and more\" come along with the rest when sync turns on and at each Sync now: the addresses of the profile's Web Data (and Account Web Data), in each layout Chrome has used (address tokens since Chrome 120, local addresses and contact info before, autofill profiles before Chrome 112), into the vault when addresses sync, without the ones it already has. The message counts them."
 },
 {
  "date": "2026-12-15",
  "version": "1.75.3",
  "kind": "fix",
  "area": "desktop",
  "title": "Bring the bookmarks Chrome keeps in the Google account",
  "note": "Chrome signed in to a Google account keeps the account's bookmarks in AccountBookmarks (Chrome 159 names it so); Sid read only Bookmarks and an older Account Bookmarks, so it brought 0 bookmarks from such a profile. Both account files are read now. When this build of the engine cannot add extensions by itself, the message says to add them from the list under Sync status."
 },
 {
  "date": "2026-12-15",
  "version": "1.75.2",
  "kind": "fix",
  "area": "desktop",
  "title": "Sync no longer stops for good after the account's keys change; Sync now reads Chrome at once",
  "note": "The local sync state is named after the server and account, and sealed with a key from the account key. After Start over (new keys, same account) the old file no longer opened, and every sync failed with \"Sid couldn't save the local sync state\", so no sync ever completed and nothing after it ran, Chrome's bringing included. A state that does not open with this key now starts afresh and is replaced at the next save."
 },
 {
  "date": "2026-12-15",
  "version": "1.75.1",
  "kind": "fix",
  "area": "profile",
  "title": "A window keeps \"bring Chrome\" and the extensions to install when it saves",
  "note": "A window saves only the profile fields listed in Profile::apply_changes, and the account's bring_chrome, pending_extensions and offered_extensions were not listed: the flag set by \"Yes, I'm in\" or Sync now was gone at the next read of the file, so Chrome's bookmarks, history and extensions were never brought, and synced extensions waiting to be installed were dropped. They are listed now. Finding no Chrome profile is said instead of nothing, and macOS refusing Chrome's folder is caught at more points."
 },
 {
  "date": "2026-12-15",
  "version": "1.75.0",
  "kind": "new",
  "area": "desktop",
  "title": "Sync now brings what is new in Chrome, where it stands there",
  "note": "People keep using Chrome beside Sid. Sync now reads Chrome on this computer again, as after \"Yes, I'm in\", and adds what is new there: bookmarks, history, Chrome Web Store extensions and passwords. A bookmark added in Chrome goes into the folder of the same name and place in Sid (one folder named Chrome when the profile had its own bookmarks first), instead of a new Chrome folder at each press; what Sid already has is left as it is. A refusal by macOS is said again at each press."
 },
 {
  "date": "2026-12-15",
  "version": "1.74.3",
  "kind": "fix",
  "area": "desktop",
  "title": "Say when macOS keeps Chrome's data from Sid, and bring it once allowed",
  "note": "After \"Yes, I'm in\", Sid brings Chrome's bookmarks, history, extensions and passwords from this Mac. When macOS refused to open Chrome's folder (other apps' data needs Full Disk Access), Sid took it for no Chrome at all and gave up without a word. It now tells the person once, opens Privacy & Security > Full Disk Access, and keeps the bringing due, so it happens at the first sync after Sid is allowed and reopened."
 },
 {
  "date": "2026-12-15",
  "version": "1.74.2",
  "kind": "fix",
  "area": "desktop",
  "title": "Start over works while this computer waits for the account key",
  "note": "A computer that signed in with Google but has no account key yet has no signed-in account, so Start over found no server and said at once that Sid couldn't reach it, without sending anything. It now goes to the server the sign-in used: the profile's own, else the one this copy of Sid offers."
 },
 {
  "date": "2026-12-15",
  "version": "1.74.1",
  "kind": "fix",
  "area": "profile",
  "title": "A saved account server that moved follows the move",
  "note": "Profiles that saved https://browser.acornapply.com as their account server now load it as https://helpmesid.com, where Sid's hosted server moved on 2026-12-15; a rebuild alone would have kept them on the retired address."
 },
 {
  "date": "2026-12-15",
  "version": "1.74.0",
  "kind": "new",
  "area": "agent",
  "title": "\"remind me…\" — the agent adds a reminder once the person allows it",
  "note": "On sid-harness c29b5a5, whose runs are given the reminder tools beside the browser's own data (docs/full-agent-harness.md §4.6):"
 },
 {
  "date": "2026-12-15",
  "version": "1.73.0",
  "kind": "new",
  "area": "agent",
  "title": "Reminders, a kind of scheduled task that Sid tells you",
  "note": "The owner's decision of 2026-12-15 (docs/full-agent-harness.md §10.1): a reminder is a scheduled item of its own kind. It comes up as tasks do, is told to the person, waits until they mark it done or put it off, and never runs anything. On sid-harness 202a3f2."
 },
 {
  "date": "2026-12-15",
  "version": "1.72.0",
  "kind": "new",
  "area": "agent",
  "title": "Take over the agent's tab and give it back, in every view",
  "note": "docs/full-agent-harness.md §11 W4b, on sid-harness fd6d026: while the person works the run's tab the run waits, and once they give it back it looks at the page again instead of carrying out what it planned before."
 },
 {
  "date": "2026-12-15",
  "version": "1.71.0",
  "kind": "new",
  "area": "agent",
  "title": "The Today rail's Upcoming shows the next two days of Google Calendar",
  "note": "Upcoming now lists the events of the next 48 hours beside the scheduled tasks' next runs, as docs/full-agent-harness.md §4.6 says, with Prepare (the request goes into the prompt, to send or change)."
 },
 {
  "date": "2026-12-15",
  "version": "1.70.0",
  "kind": "new",
  "area": "agent",
  "title": "The Full Agent's Today rail on real data",
  "note": "The left rail of Full Agent, drawn until now only in the demo, shows the day the harness orders (sid-harness 284489e, `mission::agenda::today`):"
 },
 {
  "date": "2026-12-15",
  "version": "1.69.1",
  "kind": "new",
  "area": "",
  "title": "The account server moves to helpmesid.com, with the new Google iOS client",
  "note": "The iPhone app's default account server is now https://helpmesid.com, and Continue with Google uses the iOS client of the new Google Cloud project. The Mac takes both from its build (SID_SERVER_URL and the sign-in client), so the release runner's .env must name helpmesid.com too (docs/release-runner.md)."
 },
 {
  "date": "2026-12-15",
  "version": "",
  "kind": "fix",
  "area": "third-party",
  "title": "Update cargo-lock-sha256 and sid-harness URL in notices",
  "note": ""
 },
 {
  "date": "2026-12-15",
  "version": "1.69.0",
  "kind": "new",
  "area": "desktop",
  "title": "Sid accounts sign in with Google only, no email form",
  "note": "The owner's rule (2026-12-15): a Sid account signs in only with an OAuth provider (Google, Microsoft, Apple), and until the others are finished only \"Continue with Google\" shows."
 },
 {
  "date": "2026-12-15",
  "version": "1.68.1",
  "kind": "fix",
  "area": "",
  "title": "A local bundle offers Continue with Google, and the email sheet is laid out",
  "note": "A bundle built with packaging/build.py had no account server and no Google sign-in client compiled in (only release.py passed them), so Settings > Sid Account fell back to the email form with an empty server field. The 1.68.0 bundle at target/SID.app was such a build."
 },
 {
  "date": "2026-12-15",
  "version": "1.68.0",
  "kind": "new",
  "area": "agent",
  "title": "The preview of a mission's tab on its card",
  "note": "W4 of docs/full-agent-harness.md §11, on sid-harness cf80b7a: each look hands its own picture to the platform as the preview of the run's tab, so a preview asks the page nothing more."
 },
 {
  "date": "2026-12-15",
  "version": "1.67.0",
  "kind": "new",
  "area": "ask",
  "title": "One card for a question with answers in every view",
  "note": "W3 of docs/full-agent-harness.md §11, on the answers W2 gave every question (harness e669ae5)."
 },
 {
  "date": "2026-12-15",
  "version": "1.66.0",
  "kind": "new",
  "area": "ask",
  "title": "Questions carry a few answers, one recommended, and why, to every view",
  "note": "W2 of docs/full-agent-harness.md §11, on sid-harness e669ae5 (the sibling checkout): a question's options are answers with a label, a line about each and the one the run recommends, and the question says why."
 },
 {
  "date": "2026-12-15",
  "version": "1.65.0",
  "kind": "new",
  "area": "agent-home",
  "title": "The person's profile at the top right of Full Agent",
  "note": "W1 of docs/full-agent-harness.md §11. The top bar drew the fixed letters \"AK\"."
 },
 {
  "date": "2026-12-14",
  "version": "1.64.1",
  "kind": "fix",
  "area": "agent",
  "title": "The skills' hidden pages are kept by address, one for each account",
  "note": "The owner's first run of the Gmail skill asked uid 1 and 2 after uid 0 and got uid 0's page back: the desktop's site pages and the iPhone's were kept by origin, so /mail/u/1/ never opened. Both are now kept by the address they were opened at (origin and path)."
 },
 {
  "date": "2026-12-14",
  "version": "1.64.0",
  "kind": "new",
  "area": "desktop",
  "title": "The skills that read signed-in sites are on until turned off",
  "note": "At the owner's word, the ten skills that work with the person's signed-in session (Gmail, Google Accounts, Docs, Sheets, People, Notion, Slack, X, YouTube, Image Search: the ones with functions in sid-harness's `skillset`) are on in every profile until the person turns one off; the other skills stay as they were, on once turned on."
 },
 {
  "date": "2026-12-14",
  "version": "1.63.0",
  "kind": "new",
  "area": "ios",
  "title": "The skills' site pages on WKWebView, and the phone's runs given the session skills",
  "note": "The iPhone's side of the skill set (sid-harness 9fd5d1d to a79d200):"
 },
 {
  "date": "2026-12-14",
  "version": "1.62.0",
  "kind": "new",
  "area": "desktop",
  "title": "The skills' site pages on CEF, and a scheduled run's gate on their sites",
  "note": "The Mac's side of the skill set the harness now has (sid-harness 9fd5d1d to 3ee8d16: `skillset`, `Page::site_page`, `Kind::Eval`'s skills): an agent that works with the person's signed-in session alone reads Gmail, Notion, Slack, X, YouTube, Docs, Sheets and the rest with no tab."
 },
 {
  "date": "2026-12-14",
  "version": "1.61.2",
  "kind": "fix",
  "area": "agent",
  "title": "A model server of one's own takes every call",
  "note": "With a model server of the person's own (Ollama, LM Studio), the router's questions and the checks of the screen still went to OpenAI's or OpenRouter's Decisions API, with the page's state and its pictures, on the server's key. The desktop and the phones now ask the server's chat model in words (harness 87b7fae, `sid_harness::spoken`, moved from the plan decider in `agent_settings/subscription/decide.rs`, which wraps it now), and with no decision model named the driving model decides. On the phones a server needs no key, and an answer names the pages the run looked at as its sources, as on the desktop."
 },
 {
  "date": "2026-12-14",
  "version": "1.61.1",
  "kind": "fix",
  "area": "ios",
  "title": "Live mission cards show only what a run does",
  "note": "The agent home's live cards kept buttons that only the design's review screens can carry out: Pause, See tab, To Mac and Record on a running mission, Record on a finished one, and Do it in the tab myself and Record on a failed one. They are hidden while the home draws the agent's missions, and the running card no longer says the run works in a new agent tab: it works in the tab that was in front. Stop on a card that waits for the person's part on the page now stops the mission and keeps it in the record, instead of dropping it from the home."
 },
 {
  "date": "2026-12-14",
  "version": "1.61.0",
  "kind": "new",
  "area": "ios",
  "title": "The agent home runs the person's missions",
  "note": "The iPhone's full agent home draws the agent's missions now (docs/agent-core.md H4.5.2): Sid's menu and the tab switcher open it live (`AgentLiveView`). What the composer gets starts a mission on the tab in front, or answers in words the question a mission waits on; the Sid pane shows the request, the mission's live card and its answer, and the missions pane draws each mission as the design's cards do: running with its steps (the plan's, else what it did since the request), waiting for the person (slide to allow, choose an option, answer in the chat, carry on after their part on the page), failed with Try again, finished with its answer, or stopped. Stop, Don't allow and Drop are intents of the mission's; missions kept from before are taken up from the app's folder (the bridge's new `kept`). The design's review screens keep their sample data, and a long press on the home's label still opens their index."
 },
 {
  "date": "2026-12-14",
  "version": "1.60.0",
  "kind": "new",
  "area": "ios",
  "title": "Simple Sid asks the agent, with the person's model key",
  "note": "The iPhone's simple Sid runs on the harness now (docs/agent-core.md H4.5): with a model key, what the person asks in a tab is a mission of its own, run on that tab's page through the bridge (`AgentHub` over `MobileAgent`, on `AgentPage`), and the mission is the conversation: what the person said, Sid's answers with the pages they drew on, the questions with buttons to answer them (options, Allow or Don't allow, Yes or No, Done on the page, Skip), what is typed answering a question for a detail, and while the run goes on, the line of what it does and a Stop. Without a key, Sid answers from the page's text as before."
 },
 {
  "date": "2026-12-14",
  "version": "1.59.2",
  "kind": "new",
  "area": "ios",
  "title": "The agent works a page by script events where there is no real input",
  "note": "The harness now works a page that takes no real input by its page script's events (sid-harness dc4328d, docs/agent-core.md H4.4): on the iPhone's web view a click, typing and keys reach the page as a person's would, and a drag or a file to attach is the person's to do. The bridge's file message says to ask the person, and its test presses a key through the page script."
 },
 {
  "date": "2026-12-14",
  "version": "1.59.1",
  "kind": "new",
  "area": "ios",
  "title": "The agent's page on WKWebView",
  "note": "The iPhone app answers the harness's page port (docs/agent-core.md H4.3) with `AgentPage`, the bridge's `MobilePage` on WebKit. The harness writes what runs in the page, its own page script as on every platform; the app runs it as the body of an async function in a content world of the agent's own (`callAsyncJavaScript`), so the page's scripts cannot see it, and hands back the JSON it returns. The picture is the viewport less the app's bars, at one pixel a point, as a JPEG. Loads go through the store (HTTPS first, the blocker's rules), back and forward are the web view's, and the pages read out of sight get web views of their own with the tab's data store, so a login holds there too. Cookie names come from the tab's store; their values never leave it."
 },
 {
  "date": "2026-12-14",
  "version": "1.59.0",
  "kind": "new",
  "area": "mobile-bridge",
  "title": "The phone's agent runs missions through the harness",
  "note": "The bridge exposes the person's missions to the iPhone app (docs/agent-core.md H4.2), run by the harness (sid-harness ea64993, e82a508): `MobileAgent` opens a mission, takes up one kept in the app's folder, carries out what the person does (`MobileIntent`, through the harness's one rule) and tells the app of each change (`MobileAgentListener`). A mission is drawn from one projection of the harness's snapshot (`MobileMission`, its lines, questions, offers, facts and end), made here once, so the Swift types are generated, not kept by hand."
 },
 {
  "date": "2026-12-14",
  "version": "1.58.0",
  "kind": "new",
  "area": "",
  "title": "Chrome's and other devices' extensions install as Chrome Sync installs them",
  "note": "Extensions now sync with their name and the version installed where they came from (ExtensionRecord.version, absent in older records), and the extensions brought from Chrome on this Mac sync beside the installed ones (AccountPreferences.pending_extensions, now with name and version) until they are installed, so the account's other Sid devices get them too."
 },
 {
  "date": "2026-12-14",
  "version": "1.57.0",
  "kind": "new",
  "area": "desktop",
  "title": "The profile's name, color and picture sync",
  "note": "Every device of a Sid account now shows the same profile: its name, its color and its picture (the signed-in account's) travel as three setting records, profile_name, profile_color and profile_picture, end-to-end encrypted with the other settings (Settings must be synced)."
 },
 {
  "date": "2026-12-14",
  "version": "1.56.0",
  "kind": "new",
  "area": "desktop",
  "title": "The signed-in account's picture is the profile's",
  "note": "As Chrome shows the Google account's picture for a signed-in profile, signing in to Sid with Google or Microsoft makes that account's picture the profile's mark (toolbar button, profile menu, profile picker); the color ring comes back when the profile signs out."
 },
 {
  "date": "2026-12-14",
  "version": "1.55.0",
  "kind": "new",
  "area": "desktop",
  "title": "Chrome on this Mac comes along when sync turns on",
  "note": "Google keeps Chrome Sync's servers to Google Chrome, so \"my Chrome data\" comes from the Chrome profile on this computer and then travels through Sid's own end-to-end encrypted sync."
 },
 {
  "date": "2026-12-14",
  "version": "1.54.0",
  "kind": "new",
  "area": "desktop",
  "title": "Continue with Microsoft, as Continue with Google",
  "note": "Settings > Sid Account signs in with a Microsoft account (personal, or work or school) the way it signs in with Google: Microsoft's page in a Sid tab, OAuth 2.0 with PKCE and a loopback redirect (http://localhost:<port>/callback, the port Microsoft ignores), Sid's Entra app registration as a public client (no secret), and the ID token handed to the account server for its nonce. Everything after the token is the same flow: a first sign-in makes the account, Turn on sync?, a second device waits for an approval code, the recovery key or the password; link, start over and delete work with either provider."
 },
 {
  "date": "2026-12-14",
  "version": "1.53.8",
  "kind": "fix",
  "area": "desktop",
  "title": "A carried window stays in front and splits only at the edges",
  "note": "Found driving a test copy of the build (80731e8):"
 },
 {
  "date": "2026-12-14",
  "version": "1.53.7",
  "kind": "fix",
  "area": "engine",
  "title": "Sid no longer crashes on its way out after page menus",
  "note": "The crash dumps in the engine's crash folder (eight since 12-13, all the stock CEF 158.0.7 framework) come in two kinds, both while Sid shuts down:"
 },
 {
  "date": "2026-12-14",
  "version": "1.53.0",
  "kind": "new",
  "area": "desktop",
  "title": "Both agent views draw the mission's changes",
  "note": "H1.4 of docs/agent-core.md, still on sid-harness 63a6c2f through the sibling patch."
 },
 {
  "date": "2026-12-14",
  "version": "1.52.0",
  "kind": "new",
  "area": "desktop",
  "title": "A tab dragged out moves a real window with the pointer",
  "note": "The window that followed a dragged tab was a picture (ghost.rs): kept inside the display, so it stopped following near the right and bottom edges; sized 1280x880 whatever the window; its page picture zoomed; and a window's only tab dragged out showed a copy of the window over itself. Seen in a test copy of the build, driven by hand-like drags."
 },
 {
  "date": "2026-12-14",
  "version": "1.51.0",
  "kind": "new",
  "area": "desktop",
  "title": "Both agent views decide through the harness's mission rule",
  "note": "H1.3 of docs/agent-core.md. It needs sid-harness 2831f8d and 63a6c2f (the mission protocol, store and host; branch feat/implement-aside-paradigm, not published), so this branch builds the sibling checkout through a `sid-harness` line in [patch.crates-io], as AGENTS.md (Dependencies) allows. The branch cannot go into main until that harness release is published and the patch line goes (packaging/harness_pin.py says so)."
 },
 {
  "date": "2026-12-14",
  "version": "1.50.0",
  "kind": "new",
  "area": "desktop",
  "title": "A tab dragged out of the strip brings its window along",
  "note": "Dragging a tab out of the strip only made its new window appear, all at once, when the mouse was let go. Now, as in Chrome, while a release would open a window of its own, that window follows the pointer: as large as the one that will open and exactly where it will open (the same kept-on-display placement), showing the grabbed tab (icon, title, +N for several) and a picture of its page, slightly see-through. Near the strip, over a split side or over another window's strip it goes, since a release there opens no window. Let go, the real window opens under it and it stays on top for 260 ms while the page settles, so the new window does not blink in."
 },
 {
  "date": "2026-12-14",
  "version": "1.49.0",
  "kind": "new",
  "area": "desktop",
  "title": "Preview Link opens a modal over the page, not a tab",
  "note": "Preview Link (in a link's menu, or a link held or Shift-Option-clicked) used to open the link as a new split tab. It now opens a preview over the page area, as Chrome's does: the page behind dimmed under a card that shows the link's page, with its icon, title and site, Open in New Tab and a close button. A press beside the card, Escape, Cmd-W in the preview or switching tabs closes it."
 },
 {
  "date": "2026-12-14",
  "version": "1.48.1",
  "kind": "fix",
  "area": "desktop",
  "title": "Pages keep up with the window while it is resized",
  "note": "The page views were put where the layout drew them only by the window's 10 ms poll, so during a live resize the page lagged a frame or more behind the chrome and its edges shook. Each frame now ends with the pages on show (front page, split partner) moved to where that frame put them, deferred to right after the draw in the same run-loop turn, so the move lands with the frame GPUI presents."
 },
 {
  "date": "2026-12-14",
  "version": "1.48.0",
  "kind": "new",
  "area": "desktop",
  "title": "The Full Agent is a view of the panel's chats, one agent",
  "note": "The Full Agent had a run, a thread and an event pump of its own above the shared harness. Its thread (`full_chat`) lived as long as the window and was never reset, so every mission was told the earlier ones: on 12-13 a mission the person had stopped became the milestones of the next one, which skipped the steps it was asked to take. The panel, whose chats are per tab, did not have the problem."
 },
 {
  "date": "2026-12-14",
  "version": "1.47.0",
  "kind": "new",
  "area": "ios",
  "title": "A first run offers to sign in, as Chrome's does",
  "note": "The owner asked for Chrome's first-run question on the iPhone too (the Mac asks it when a new profile is made; the iPhone has no profiles, so it comes once per install)."
 },
 {
  "date": "2026-12-14",
  "version": "1.46.0",
  "kind": "new",
  "area": "ios",
  "title": "Sign in and sync like Chrome, passwords included",
  "note": "The owner asked for the iPhone to work as the Mac now does (Chrome's way): a Google sign-in, then \"Turn on sync?\", then everything synced, passwords included."
 },
 {
  "date": "2026-12-14",
  "version": "1.45.0",
  "kind": "new",
  "area": "mobile-bridge",
  "title": "Sync the iPhone vault's passwords and addresses",
  "note": "The bridge can now sync what the iPhone's vault keeps, the way the Mac syncs its own (desktop/src/app/account/sync/vault.rs), so that a sign-in can sync everything as Chrome does. Nothing in the app calls it yet."
 },
 {
  "date": "2026-12-14",
  "version": "1.44.1",
  "kind": "fix",
  "area": "desktop",
  "title": "Sign in with Google in a Sid tab, as Chrome does",
  "note": "Sign in to Sid opened Google's page in Safari whatever the default browser was (open_for_sign_in runs `open -a Safari`), and a second click did nothing for up to three minutes while the first sign-in still waited."
 },
 {
  "date": "2026-12-13",
  "version": "1.44.0",
  "kind": "new",
  "area": "ios",
  "title": "Sign in with Apple, before Google",
  "note": "The owner decided on 2026-12-13 that the first App Store submission waits for Sign in with Apple (App Review guideline 4.8). sid-server/docs/federated-sign-in.md 4.9."
 },
 {
  "date": "2026-12-13",
  "version": "1.43.0",
  "kind": "new",
  "area": "desktop",
  "title": "Sign in and turn on sync in Chrome's order",
  "note": "The owner described Chrome's order: a new profile offers to sign in or to go on without an account, Google's sign-in follows, and once it passes the browser asks whether to sync; yes syncs everything. They also want the first Google sign-in to make the account with no other step."
 },
 {
  "date": "2026-12-13",
  "version": "1.42.1",
  "kind": "fix",
  "area": "desktop",
  "title": "The profile menu offers Turn on sync… before sign-in, as Chrome's does",
  "note": "Chrome's profile menu shows \"Turn on sync…\" to a profile that is not signed in. Sid's showed \"Sid Account\" either way: it now says \"Turn on sync…\" until the profile signs in and takes the same path as a new profile's question (Settings > Sid Account, and the Google sign-in at once when this copy of Sid has one). That path no longer starts a second Google sign-in while one already waits in Settings for an invite code or for the account key."
 },
 {
  "date": "2026-12-13",
  "version": "1.42.0",
  "kind": "new",
  "area": "desktop",
  "title": "A new profile asks to turn on sync, as Chrome's does",
  "note": "The owner described Chrome: a new profile asks \"Turn on sync?\", the answer goes to Google's sign-in, and once it passes everything syncs."
 },
 {
  "date": "2026-12-13",
  "version": "1.41.0",
  "kind": "new",
  "area": "desktop",
  "title": "Sync like Chrome: a sign-in syncs everything, or customize it",
  "note": "The owner asked for account sync to work completely like Chrome's: once a profile signs in, everything syncs, passwords included."
 },
 {
  "date": "2026-12-13",
  "version": "1.40.2",
  "kind": "new",
  "area": "ios",
  "title": "Sid's iOS Google client turns Continue with Google on",
  "note": "SID_GOOGLE_IOS_CLIENT_ID is Sid's iOS OAuth client (bundle id org.sid.browser, team MKYG9C684S), a public value like SID_SERVER_URL. The account server must list it in SID_OIDC_GOOGLE_CLIENT_IDS before a sign-in with it is accepted. The app builds for the simulator with it in Info.plist; not run."
 },
 {
  "date": "2026-12-13",
  "version": "1.40.1",
  "kind": "fix",
  "area": "desktop",
  "title": "A new profile's account no longer fails on its missing folder",
  "note": "A new profile's first window starts the account worker before the profile's folder exists: the folder is made at the profile's first save, a moment later. The worker reads the saved session from the credential store under a name made from the canonical folder path, and canonicalize() of a missing folder fails. The failure is an ErrorKind::Store error, so Settings > Sid Account showed \"Sid couldn't access the system credential store.\" for the rest of the run (the service is kept per folder), though the Keychain was never asked. The Web Risk key of a new profile failed the same way."
 },
 {
  "date": "2026-12-13",
  "version": "1.40.0",
  "kind": "new",
  "area": "ios",
  "title": "Continue with Google, approve new devices, confirm deletions",
  "note": "sid-server/docs/federated-sign-in.md phase 4, the iPhone app:"
 },
 {
  "date": "2026-12-13",
  "version": "1.39.0",
  "kind": "new",
  "area": "",
  "title": "A deletion asked for on the website waits for this Mac",
  "note": "sid-server/docs/federated-sign-in.md 4.6: a delete proved only by a Google sign-in on the website now waits for an enrolled app device to confirm, or 72 hours when there is none."
 },
 {
  "date": "2026-12-13",
  "version": "1.38.1",
  "kind": "fix",
  "area": "desktop",
  "title": "An invite code in the Google sign-up, and a refused one can be retried",
  "note": "The live account server is closed to the public (SID_INVITE_CODE), and it checks the invite of a Google sign-up as of any other: the \"Create your Sid account\" offer had no field for it, so a new account could not be made there. The offer now posts an optional invite code."
 },
 {
  "date": "2026-12-13",
  "version": "1.38.0",
  "kind": "new",
  "area": "desktop",
  "title": "Continue with Google in Settings > Sid Account, and approve new devices",
  "note": "Phase 2 of sid-server/docs/federated-sign-in.md, on the Mac:"
 },
 {
  "date": "2026-12-13",
  "version": "1.37.0",
  "kind": "new",
  "area": "account",
  "title": "Sign in with Google and join with a match code",
  "note": "The client side of sid-server/docs/federated-sign-in.md, phase 1:"
 },
 {
  "date": "2026-12-13",
  "version": "1.36.0",
  "kind": "new",
  "area": "desktop",
  "title": "Redesign the tab overview and the Ask-from-any-app box",
  "note": "Tab overview, after Safari's: the bar keeps the window's own buttons clear and lines up with them, shows the tab count in its middle, a round New Tab button and a Close pill; the grid fills the window's width (layout.rs, with tests) with 16:10 pictures, a ring in the accent around the picked card, the × at the picture's corner on hover, and the icon and title under it."
 },
 {
  "date": "2026-12-13",
  "version": "",
  "kind": "new",
  "area": "account-web",
  "title": "Sid's account keys for the website's sign-up page, as WebAssembly",
  "note": "The website (sid-server/web, /account/) can now create an account and sign in without the app. The keys must still be made where the password is typed, so the new crate crates/account-web keeps exactly that part of the account library: key derivation, the account key and its password and recovery wraps, the recovery key and the device key proof, all from account::crypto and written with account::protocol's request types, so the website makes the same keys and requests as the apps. The page does the HTTP; between the two calls of a sign-in the master key stays in the module."
 },
 {
  "date": "2026-12-13",
  "version": "",
  "kind": "fix",
  "area": "google",
  "title": "Release builds carry the Google client, so Gmail and Calendar connect from Finder",
  "note": "Sid read SID_GOOGLE_CLIENT_ID and SID_GOOGLE_CLIENT_SECRET only from the environment it runs in, which a Sid opened from Finder does not have, so connecting Gmail or Calendar failed in every shipped build. The pair is now also built in at compile time (option_env!): packaging/release.py hands the runner's two values to the compiler, whole or not at all, and `check` says whether the build carries a client and stops when only one of the two is set. A pair in the environment still wins, and the id and secret are always taken together from one place. docs/google-client.md says how to make the Desktop app client and its consent screen; the runner's .env example lists the two keys."
 },
 {
  "date": "2026-12-11",
  "version": "1.34.2",
  "kind": "fix",
  "area": "release",
  "title": "Stop a passkey build whose profile does not name the signing certificate",
  "note": "A Developer ID provisioning profile lists the certificates that may sign the app (DeveloperCertificates, TN3125), and macOS refuses to open an app whose profile does not list its certificate. Nothing checked that, so a new Developer ID certificate (such as one in an organization's name once MKYG9C684S becomes an organization) signed beside an older profile would have shipped an app nobody could open."
 },
 {
  "date": "2026-12-11",
  "version": "1.34.1",
  "kind": "fix",
  "area": "",
  "title": "The keys that ask Sid from any app follow the front window even while a page has the keyboard",
  "note": "1.33.0 took the keys from a browser window only while it was the key window, but a page's own window is the key window while it has the keyboard, so a changed choice waited until Sid's own chrome was clicked. Any regular browser window now offers its profile's keys, and they are taken when they differ from the registered ones and the window is the frontmost browser window (NSApp's window order, asked only then)."
 },
 {
  "date": "2026-12-11",
  "version": "1.34.0",
  "kind": "new",
  "area": "",
  "title": "Passkeys get ready for Apple's browser entitlement; phone passkeys need Bluetooth's purpose",
  "note": "Teardown row fill-passkeys (blocked on Apple). Everything short of Apple's approval:"
 },
 {
  "date": "2026-12-11",
  "version": "1.33.0",
  "kind": "new",
  "area": "",
  "title": "Ask Sid from any app with a key of the whole system",
  "note": "Teardown row d-global. Nothing could start Sid's agent from another app; Edge, Dia, Aside and Comet open a small box on a global key."
 },
 {
  "date": "2026-12-11",
  "version": "1.32.0",
  "kind": "new",
  "area": "",
  "title": "Drag a tab to the page's edge to split the window, and drag the divider",
  "note": "Teardown row d-split-drag. A window was split only from the tab menu or the ... menu, the two pages were equal and had no divider; Chrome, Edge, Firefox, Brave and Arc split by dragging a tab."
 },
 {
  "date": "2026-12-11",
  "version": "1.31.1",
  "kind": "new",
  "area": "",
  "title": "Delete a Sid account from the iPhone; the privacy manifest names its ids",
  "note": "For App Store review: Apple asks that an app that can make an account can also delete it (guideline 5.1.1(v)), and that the privacy manifest matches what is collected."
 },
 {
  "date": "2026-12-11",
  "version": "1.31.0",
  "kind": "new",
  "area": "",
  "title": "A pinch on the trackpad opens a tab overview, as in Safari",
  "note": "Teardown row d-pinch. There was no pinch gesture and no grid of tabs to open with one; Safari is the one browser in the table with the gesture."
 },
 {
  "date": "2026-12-11",
  "version": "1.30.3",
  "kind": "fix",
  "area": "",
  "title": "Command-Q is held to quit from Sid's own window too",
  "note": "The window's own Quit listener (window/view.rs) runs BrowserWindow::request_quit and stops the action there, so the hold added in 1.30.0 reached only a Quit that no Sid window took (a page's window in front). request_quit now asks app::hold_quit first as well."
 },
 {
  "date": "2026-12-11",
  "version": "1.30.2",
  "kind": "new",
  "area": "",
  "title": "A tab sent to the iPhone arrives as a notification through APNs",
  "note": "The iPhone app's half of push for send-tab (the server's sender is a separate change in sid-server). Only in builds whose team may use push (SID_CAPABILITIES push or browser, 1.29.3):"
 },
 {
  "date": "2026-12-11",
  "version": "1.30.1",
  "kind": "fix",
  "area": "",
  "title": "The run history lists only runs that kept steps",
  "note": "Teardown row ai-run_history, failed by hand with the cause unknown. The owner's runs folder shows a likely one: short tasks that answer in one go (Rewrite Selection, a question about the history) and runs that ended before their first step leave a folder with task.md only. The list showed them first, newest, as \"0 steps\" with the prompt as their task, and their page said only \"This run kept no steps.\" (12-11: 6 of the day's 15 folders, e.g. 08:55, 09:04, 10:59, 12:07)."
 },
 {
  "date": "2026-12-11",
  "version": "1.30.0",
  "kind": "new",
  "area": "",
  "title": "Hold Command-Q to quit, as in Chrome",
  "note": "Teardown row d-hold-quit. Command-Q quit at once; the only guard was Warn before quitting, a dialog that is off by default. Chrome, Firefox, Brave, Arc, Dia, Aside and Comet hold the key instead."
 },
 {
  "date": "2026-12-11",
  "version": "1.29.4",
  "kind": "fix",
  "area": "",
  "title": "A Stop ends the plan's program the run was waiting for",
  "note": "On a Claude or ChatGPT plan, Stop ended the run's wait for the model but not the call. The program went on, unread, until it answered or reached its 180 s limit. Meanwhile it held one of the four places for the plan's calls, and the plan's usage, so a run started right after a Stop could wait behind it."
 },
 {
  "date": "2026-12-11",
  "version": "1.29.3",
  "kind": "new",
  "area": "",
  "title": "One setting says what the iPhone build's team may sign; passkeys behind it",
  "note": "The iPhone app is about to move from a free personal team to a paid one, and later to Apple's browser entitlement. One build setting now says which, SID_CAPABILITIES in Common.xcconfig (set it in Local.xcconfig):"
 },
 {
  "date": "2026-12-11",
  "version": "1.29.2",
  "kind": "new",
  "area": "",
  "title": "Ask Sid from the iPhone's address bar",
  "note": "For the teardown row \"Ask AI from the address bar\": words typed in the address field over a web page now offer a second row, \"Ask Sid about this page\", under the search row. Choosing it closes the field and opens Sid's chat with the words as the question; the answer is the one the chat already gives (SidModel.ask, unchanged)."
 },
 {
  "date": "2026-12-11",
  "version": "1.29.1",
  "kind": "new",
  "area": "",
  "title": "Shake or pinch in on an iPhone page for Sid's summary",
  "note": "Two more ways to ask for the summary Sid's button menu already gives (SidModel.summarize, unchanged), for the teardown rows i-shake and i-pinch-sum:"
 },
 {
  "date": "2026-12-11",
  "version": "1.29.0",
  "kind": "new",
  "area": "",
  "title": "Hold a link, or Shift-Option-click it, to preview it beside the page",
  "note": "Teardown rows d-peek and page-link_preview. Preview Link was reachable only from a link's right-click menu; Safari, Firefox, Dia and Arc open a link preview from a gesture."
 },
 {
  "date": "2026-12-11",
  "version": "1.28.2",
  "kind": "new",
  "area": "",
  "title": "IPhone sign-up takes an invite code and offers the hosted server",
  "note": "The phone could not make an account on browser.acornapply.com: that server asks for an invite code and the iPhone form had no field for it (the Mac's has one since 1.27.1). Now:"
 },
 {
  "date": "2026-12-11",
  "version": "1.28.1",
  "kind": "new",
  "area": "",
  "title": "Each agent run keeps how it ended, beside its task",
  "note": "A third of the owner's runs ended with no end the harness recorded, and the folder could not tell a run the person stopped from one that failed, crashed or was cut off when Sid quit. Each run's folder now holds ending.json beside task.md:"
 },
 {
  "date": "2026-12-11",
  "version": "1.28.0",
  "kind": "new",
  "area": "",
  "title": "The mobile bridge carries an invite code and a push token",
  "note": "Two small additions to crates/mobile-bridge for the iPhone app, both thin wrappers over what the account crate already has:"
 },
 {
  "date": "2026-12-11",
  "version": "1.27.6",
  "kind": "faster",
  "area": "",
  "title": "On a plan, the history stays in the provider's cache",
  "note": "On a Claude plan, every step sent its whole history uncached. The plan transport flattened the conversation into one message and dropped the marks the harness sets at the end of its append-only history (Message::cache). In the owner's long runs only the system prompt (22.2-22.5k tokens) was read back from the cache, at every step, and the 30-75k tokens of history were sent fresh each time."
 },
 {
  "date": "2026-12-11",
  "version": "1.27.5",
  "kind": "fix",
  "area": "",
  "title": "An agent run sees its page while the page is parked out of sight",
  "note": "A run the person started, in the panel or in Full Agent, now takes the picture of each look while its page is parked beside the window: while Full Agent is shown, or while another tab is in front. Chromium still lays out and paints a parked page (Engine::prepare_background, the anti-throttling switches), and Page.captureScreenshot asks a page for a frame even when it is out of sight (Chromium 158 page_handler.cc; its CHECK for a hidden page sits behind kCDPScreenshotNewSurface, off by default). Before, every look of a Full Agent mission was map-only, in hybrid mode too: 19 of 27 looks in the owner's last run."
 },
 {
  "date": "2026-12-11",
  "version": "1.27.4",
  "kind": "fix",
  "area": "",
  "title": "A bug in an agent run ends that run, not the browser",
  "note": ""
 },
 {
  "date": "2026-12-11",
  "version": "1.27.2",
  "kind": "fix",
  "area": "",
  "title": "Build on the published sid-harness 0.3.1 instead of a local checkout",
  "note": "sid-harness 0.3.1 is on crates.io, so the path patch to ../sid-harness is gone and Cargo.lock pins the registry crate again. A fresh checkout (CI, the release runner) can now build Sid, and a release no longer embeds code that nobody else can fetch. THIRD_PARTY.md follows the new Cargo.lock."
 },
 {
  "date": "2026-12-11",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "Update .gitignore to include .env and secrets directories",
  "note": ""
 },
 {
  "date": "2026-12-11",
  "version": "",
  "kind": "fix",
  "area": "packaging",
  "title": "Look at a published release as a visitor, name it for what it holds",
  "note": "After publishing, release.py now reads the release the way the app and the website do, signed out: the latest release, the four files at their sizes, the checksums and signature as downloaded verifying against the update key, and the Download button's address leading to the disk image. publish refuses a tag that is not v<version of what was built>, and verify ignores Finder's .DS_Store. Tooling only, no version bump."
 },
 {
  "date": "2026-12-11",
  "version": "",
  "kind": "fix",
  "area": "packaging",
  "title": "A release never goes out without Tor",
  "note": "The 1.27.1 build lost its connection to dist.torproject.org while fetching Tor's hashes, warned and went on, and would have been notarized without Tor. The download is now tried three times, release.py sets SID_REQUIRE_TOR=1 so a build that still has no Tor stops, and verify looks for the Tor executable inside the app. Tooling only, no version bump."
 },
 {
  "date": "2026-12-11",
  "version": "",
  "kind": "new",
  "area": "packaging",
  "title": "Publish with a token that can write to sid-releases only",
  "note": "SID_RELEASES_TOKEN (a fine-grained token) is given to every gh call of release.py, so the Mac's own broad gh login is not what publishes. The runner guide says to run config.sh where the tools are found (the runner keeps that PATH) instead of putting PATH in .env. Tooling and docs only, no version bump."
 },
 {
  "date": "2026-12-11",
  "version": "1.27.1",
  "kind": "new",
  "area": "",
  "title": "Sign-up takes an invite code, for account servers that are closed to the public",
  "note": "The hosted server answers registration_closed to a sign-up without its invite code, and the sign-up form had no place to type one. Settings > Account > Create account now has an optional Invite code field (only a registration sends it; trimmed, at most 128 characters, no control characters), and the closed-server message says the code may be wrong. THIRD_PARTY.md follows the new Cargo.lock."
 },
 {
  "date": "2026-12-11",
  "version": "",
  "kind": "fix",
  "area": "packaging",
  "title": "A release starts from current notices; verify says when the signature check passes",
  "note": "THIRD_PARTY.md travels in every archive and the build writes a new one when it is older than Cargo.lock, so a tag could hold different notices than the ones that shipped. release.py check now refuses that and says to run packaging/third_party.py and commit. Tooling only, no version bump."
 },
 {
  "date": "2026-12-11",
  "version": "",
  "kind": "new",
  "area": "packaging",
  "title": "Release from the maintainer's Mac with one command and a tag",
  "note": "packaging/release.py checks, builds (patched engine, Developer ID, notarization), signs the checksums, verifies the result as Gatekeeper and the app will, and publishes to sid-releases, then checks what GitHub serves. release.yml runs it on a self-hosted runner on a v* tag; ci.yml's package job is a manual trial build only. docs/release-runner.md sets the runner up. Tooling and docs only, no version bump."
 },
 {
  "date": "2026-12-11",
  "version": "",
  "kind": "fix",
  "area": "packaging",
  "title": "Before notarization check only the seal, not Gatekeeper",
  "note": "A Developer ID build was stopped by its own check: Gatekeeper accepts the app only after Apple has notarized it, and verify_app ran before that. Now the seal is checked first and notarize_app runs the full check after stapling. Tooling only, no version bump."
 },
 {
  "date": "2026-12-11",
  "version": "1.27.0",
  "kind": "new",
  "area": "",
  "title": "An extension's side panel slides in and fades in, without a flash",
  "note": ""
 },
 {
  "date": "2026-12-11",
  "version": "1.26.2",
  "kind": "fix",
  "area": "",
  "title": "Tabs show their site's icon, and a turning ring while they load",
  "note": ""
 },
 {
  "date": "2026-12-11",
  "version": "1.26.1",
  "kind": "fix",
  "area": "",
  "title": "Open files dropped where no page is, and log each drop",
  "note": "A file dropped on the start page, the tab strip, the toolbar or the sidebar fell on Sid's own window, where no page is to hand it to Chromium, and nothing happened. The window now takes such a drop: the engine approves each whole path as the start of a tab (`Engine::approve_dropped_file`) and the files open in tabs after the one in front, in the order they were dragged, the first one shown."
 },
 {
  "date": "2026-12-11",
  "version": "1.26.0",
  "kind": "new",
  "area": "",
  "title": "Chrome-style downloads, extension side panels, \"Add to Sid\" that stays",
  "note": ""
 },
 {
  "date": "2026-12-11",
  "version": "1.25.0",
  "kind": "new",
  "area": "",
  "title": "Tor built in and shown, tab group labels, the agent's tabs, history and bookmarks",
  "note": "Tor windows: the official Tor Expert Bundle is built into the app (packaging/macos/bundle.py runs `sid --install-tor`, the app's own download and check of the Tor Project's signed list of hashes, into Contents/Resources/tor; without the network the app is built without it and Settings > Tor Window offers the download). A Tor window is drawn in Tor's purple, its bar fills as Tor connects and says the step in words, and its start page shows the progress, the four steps and what they mean. Once Tor is connected, Sid asks check.torproject.org through Tor whether the window's traffic comes from the Tor network; \"Test in a page\" opens the same check. Settings > Tor Window says how to tell that Tor works. app/tor.rs is split (install, copies, check, stage) to stay under 500 lines."
 },
 {
  "date": "2026-12-11",
  "version": "1.24.2",
  "kind": "fix",
  "area": "",
  "title": "Take a dropped file where Chromium asks for it",
  "note": "1.24.1 waited for a dropped file to navigate the page it fell on. Chromium 158 does not do that: it asks the embedder to open each dropped file in a tab of its own (OpenURLFromTab with a new foreground tab for the first file, new background tabs for the rest), so the page never navigated and nothing happened; in Chrome style the request was left to a window nobody sees."
 },
 {
  "date": "2026-12-11",
  "version": "1.24.1",
  "kind": "fix",
  "area": "",
  "title": "Open files dropped on a page in tabs of their own",
  "note": "Dropping a local file on a page did nothing: Chromium tries to open it in the very tab it fell on, and Sid never loads a file:// address (the address bar, the agent and links on pages stay refused)."
 },
 {
  "date": "2026-12-11",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Enhance extension management and site access controls",
  "note": ""
 },
 {
  "date": "2026-12-11",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Add codesigning for macOS bundle programs",
  "note": ""
 },
 {
  "date": "2026-12-11",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Enhance shortcut management and UI responsiveness",
  "note": ""
 },
 {
  "date": "2026-12-10",
  "version": "1.24.0",
  "kind": "new",
  "area": "ios",
  "title": "Optional pull-down action picker, off by default",
  "note": "Chrome's picker, behind Settings > Pull down for actions: pull the page down and three round buttons show in the room the pull opens (new tab, reload, close tab); slide left or right to pick, let go to act. Straight down reloads; pushing back up first does nothing. A tap of the Taptic Engine marks the ready point and each change of choice; a new tab from a private tab is private."
 },
 {
  "date": "2026-12-10",
  "version": "1.23.1",
  "kind": "new",
  "area": "ios",
  "title": "Privacy manifests for the app, the share extension and the widgets",
  "note": "The App Store needs a PrivacyInfo.xcprivacy in each bundle. The synchronized folders copy them in (checked in the built bundles)."
 },
 {
  "date": "2026-12-10",
  "version": "1.23.0",
  "kind": "new",
  "area": "ios",
  "title": "Web extensions through WebKit's WKWebExtension",
  "note": "On iOS 18.4 and later Sid loads unpacked web extensions; below that, Settings says they need a newer iOS and nothing else changes."
 },
 {
  "date": "2026-12-10",
  "version": "1.22.0",
  "kind": "new",
  "area": "ios",
  "title": "Watch a page, or a part of it, for changes",
  "note": "Safari's Notify Me without AI. The page menu offers \"Watch this page for changes\" and, for text selected on the page, \"Watch the selected text for changes\"; a watched page offers \"Stop watching this page\". Never in a private tab."
 },
 {
  "date": "2026-12-10",
  "version": "1.21.0",
  "kind": "new",
  "area": "ios",
  "title": "Home Screen and Lock Screen widgets",
  "note": "Sid had App Shortcuts but no widgets. A WidgetKit extension (SIDWidgets) now offers two, in English and Korean:"
 },
 {
  "date": "2026-12-10",
  "version": "1.20.0",
  "kind": "new",
  "area": "ios",
  "title": "Hand the page in front to a Mac or an iPad",
  "note": "Sid on the iPhone took pages handed over by Handoff but never offered its own. The page in front is now an NSUserActivity of the browsing-web type, so a Mac or an iPad on the same Apple Account can continue it (a Mac opens it in its default browser)."
 },
 {
  "date": "2026-12-10",
  "version": "1.19.0",
  "kind": "new",
  "area": "ios",
  "title": "The stack pages card by card, with the card in focus whole",
  "note": "The stack was a scroll view of overlapping cards: only the last card showed whole, and sliding it moved title rows past without any card coming into focus. In the carousel each swipe brings a card to the middle and ticks; the stack now does the same, up and down."
 },
 {
  "date": "2026-12-10",
  "version": "1.18.3",
  "kind": "fix",
  "area": "ios",
  "title": "Tab cards swipe inside the scrolling switcher, and the carousel pages",
  "note": "The carousel did not page and the stack did not scroll when the finger started on a card, and in the grid a card often snapped back in the middle of a swipe. Each card's swipe was a SwiftUI DragGesture inside the layout's ScrollView. From iOS 18, SwiftUI gestures run on UIKit's recognizers, and the card's drag and the scroll view's pan raced for every touch. Whichever began first won: the card held the scroll view still, or the scroll view cancelled the card's drag halfway. Disabling scrolling from inside the drag came too late."
 },
 {
  "date": "2026-12-10",
  "version": "1.18.2",
  "kind": "fix",
  "area": "agent",
  "title": "On a Mac, the agent's keys edit as a Mac keyboard does",
  "note": "The agent's keys reach the page through DevTools (Input.dispatchKeyEvent), past AppKit's key bindings and the Edit menu. On a Mac those are what make ⌘⇧↓ select to the end, ⌘Z undo and ⌥⌫ take a word, so the page did nothing for them. Only Control/Meta+a had its command (SelectAll)."
 },
 {
  "date": "2026-12-10",
  "version": "1.18.1",
  "kind": "fix",
  "area": "ios",
  "title": "Rearranging tabs makes room while a card is carried",
  "note": "In \"Rearrange tabs\" a card could be picked up, but nothing moved until it was dropped on another card. The drag also showed a copy badge, as if the tab were being duplicated."
 },
 {
  "date": "2026-12-10",
  "version": "1.18.0",
  "kind": "new",
  "area": "ios",
  "title": "Opening the tab switcher shrinks the page into its card",
  "note": "Opening a tab from the switcher grew its card's picture into the page, but opening the switcher itself only faded it in, a little larger at first. Now the way in mirrors the way out, as in Safari: the page shrinks into its card while the switcher fades in around it."
 },
 {
  "date": "2026-12-10",
  "version": "1.17.0",
  "kind": "new",
  "area": "ios",
  "title": "The tab switcher moves on springs, follows the finger, and zooms a tab open",
  "note": "Every layout of the tab switcher (grid, list, stack, carousel) moved on the design's CSS timing curves (agEase, agSpring, cssEase, an ease-in for a leaving card), which neither keep the finger's speed nor can be taken over halfway, and the switcher only faded in and out. It did not feel like the system's own screens."
 },
 {
  "date": "2026-12-10",
  "version": "1.16.3",
  "kind": "fix",
  "area": "ios",
  "title": "The address bar's lock shows the connection's security, not the blocker",
  "note": "The lock (or shield, or warning) at the left of the address is about the connection: 1.15.7 had it open the site info, with the blocked count and the blocking switch, which belong to the blocker."
 },
 {
  "date": "2026-12-10",
  "version": "1.16.1",
  "kind": "fix",
  "area": "ios",
  "title": "A tap on the Sid button opens its menu; firmer haptics for history and reload",
  "note": "The Sid button's menu (lasso, summary, voice, agent home, new tab) opened only on a long press; a tap raised the page chat, so the menu read as missing."
 },
 {
  "date": "2026-12-10",
  "version": "1.16.0",
  "kind": "new",
  "area": "ios",
  "title": "A proxy for pages, set by address and port",
  "note": "Sid had no way to send pages through a proxy."
 },
 {
  "date": "2026-12-10",
  "version": "1.15.7",
  "kind": "new",
  "area": "ios",
  "title": "The address bar's shield opens site info, with the blocked count",
  "note": "The shield (or lock, or warning) at the left of the address only started typing, like the rest of the pill, and the site info had no count: WebKit blocks with the compiled rules without saying what it stopped."
 },
 {
  "date": "2026-12-10",
  "version": "1.15.6",
  "kind": "fix",
  "area": "ios",
  "title": "Translate into a language of your choice, and pairs the framework knows",
  "note": "Pages could only be translated into the device's language, with no way to pick another: on an English device \"Translate page\" on an English page only said it was in English already. And the device's language went to the Translation framework as the device has it, region and all (\"en-KR\" on an English device set to Korea), which the framework does not know, so the offer never came and translations failed."
 },
 {
  "date": "2026-12-10",
  "version": "1.15.5",
  "kind": "new",
  "area": "ios",
  "title": "Haptics for history, reload and tabs; Sid button in the wide bar",
  "note": "Back, forward, a jump in the history list, reload and stop now give a light tap of the Taptic Engine, and so does WebKit's swipe from the screen's edge (a main-frame back/forward navigation that Sid's own buttons did not ask for within the last second, so a button is never tapped twice). Opening a new tab (toolbar, switcher, wide bar), closing one (toolbar, switcher card swipe, its X or its menu, wide bar) tap lightly, closing all taps a little harder. Tabs that close or open on their own (archive, a page closing itself) stay quiet. All of it follows the haptics setting."
 },
 {
  "date": "2026-12-10",
  "version": "1.15.4",
  "kind": "new",
  "area": "ios",
  "title": "Native context menu with a page preview on tab cards",
  "note": "A long press on a tab card opened a drawn popover anchored to the card's title row. It is now the system context menu, as Safari's tabs have: the card lifts, the page is shown large above the menu (the card's title row over its picture, up to 320 pt wide, private tabs still show the mask), and the menu offers what the popover did with SF Symbols and sections: move to start, move to end, duplicate, add to group, remove from group, and a destructive Close. The conditions for each item are unchanged. Rearrange mode still takes the card's touches, so the menu and dragging never meet."
 },
 {
  "date": "2026-12-10",
  "version": "1.15.3",
  "kind": "new",
  "area": "ios",
  "title": "Sid mark pull-to-refresh and the page's colour behind the status bar",
  "note": "Pull-to-refresh drew the system spinner. It now draws the Sid mark, in Core Animation inside the same UIRefreshControl (whose spinner gets a clear tint): the mark's two halves sweep in from apart and turned back and close as the page is pulled; the release locks them with a spring pop and a light haptic (off with the haptics setting), then they turn half a turn a beat with a small overshoot, parting and closing at each beat under a pulsing accent glow. The mark is point-symmetric, so the turning has no seam; the refresh ends at the end of a beat (one beat at least, so cached reloads still show it) and the mark sinks back into the page. Reduce Motion gets a breathing mark instead."
 },
 {
  "date": "2026-12-10",
  "version": "1.15.2",
  "kind": "new",
  "area": "ios",
  "title": "Native menu and segmented control in the tab switcher",
  "note": "The round \"...\" button of the tab switcher opened a drawn popover; it is now a system Menu (it grows out of the Liquid Glass button on iOS 26) with SF Symbol items, sections, a destructive Close all and the recently closed tabs. The list of closed tabs is refreshed whenever the tabs change, since a system menu has no moment of opening."
 },
 {
  "date": "2026-12-10",
  "version": "1.15.1",
  "kind": "new",
  "area": "ios",
  "title": "Native switches, segmented controls and glass steppers in Settings",
  "note": "Settings drew its own switch, segmented control and A-/A+ stepper. They are now the system's: switch rows use Toggle (UISwitch, the switch itself takes the tap as in iOS Settings, VoiceOver reads the row title as its label), the segmented control is Picker(.segmented), and the stepper buttons are Liquid Glass round buttons in one GlassEffectContainer on iOS 26 (bordered buttons before), with a numeric content transition and selection haptic. Colours still come from the sid tokens. Covers the Settings home, Appearance and the Reading settings."
 },
 {
  "date": "2026-12-10",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Add early answers handling for DevTools requests and improve observer structure",
  "note": ""
 },
 {
  "date": "2026-12-10",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement event handling for sidebar interactions and enhance request validation",
  "note": ""
 },
 {
  "date": "2026-12-10",
  "version": "1.14.0",
  "kind": "new",
  "area": "ios",
  "title": "Liquid Glass for Agent mode and the whole browser",
  "note": "On iOS 26 and later the app's own surfaces are the system's Liquid Glass; before that every surface is drawn exactly as it was (each helper takes the old flat or blurred look as its fallback). The iOS 26 SDK is still named only in SidGlass.swift."
 },
 {
  "date": "2026-12-10",
  "version": "1.13.0",
  "kind": "new",
  "area": "ios",
  "title": "Reading and page tools, tab groups and lock, voice search, scanner, shortcuts, vault",
  "note": "Brings the iOS app level with the other mobile browsers in what a person does with a page, without a connection to an AI agent."
 },
 {
  "date": "2026-12-10",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement session handling and fetch requests for scripts",
  "note": ""
 },
 {
  "date": "2026-12-10",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Add session cookie handling and navigation commands",
  "note": ""
 },
 {
  "date": "2026-12-09",
  "version": "1.12.0",
  "kind": "new",
  "area": "ios",
  "title": "Glass bars over the page, first-run shortcuts, swipeable tab carousel",
  "note": "The address and tool bars are now the chrome colour over a blur of the page, which runs behind them and keeps its content clear by the bars' height (the web view through its content inset, the new tab page through content margins), as the design draws them. The carousel of tabs pages again (the flick-up-to-close gesture no longer takes the sideways drag). A new profile starts with a few well-known sites on the new tab page, removable like any shortcut."
 },
 {
  "date": "2026-12-09",
  "version": "1.11.0",
  "kind": "new",
  "area": "ios",
  "title": "One-page settings, Ask Sid card, four tab layouts",
  "note": "Settings is one page that scrolls through the groups like the design (address bar position, theme, screen, privacy, Sid AI, general), with the deeper pages behind rows. The new tab page has the Ask Sid card. The tab switcher can show the tabs as a grid, a list, a stack or a swipeable row, chosen from the menu with a picture for each; its menu no longer opens as a full-height white panel. The haptics switch is honoured everywhere."
 },
 {
  "date": "2026-12-08",
  "version": "1.10.1",
  "kind": "fix",
  "area": "ios",
  "title": "The lasso reads text from any page and keeps clear of the status bar",
  "note": "The lasso only knew paragraphs and list items, so a page of divs and spans (a search result page) gave no text and no buttons. It now reads every visible piece of text, grouped by its block. The hint no longer sits under the Dynamic Island, and the hint and its buttons are Liquid Glass."
 },
 {
  "date": "2026-12-08",
  "version": "1.10.0",
  "kind": "new",
  "area": "ios",
  "title": "Page menu on system sheets, omnibox like the design, Sid chat and lasso",
  "note": "The bottom sheet is now the system's own sheet (Liquid Glass on iOS 26), which also fixes the page menu that never appeared. The address editor no longer outgrows the screen, shows the bookmarks and recent pages before anything is typed, the copy/share chips, the www/.com/.kr/ keys with the system paste button, and finishes a host from the visited pages. Sid's button is a system menu: a tap raises the page chat (a system sheet with a half detent, answers picked from the page text until a model is plugged in behind SidAnswerProvider), a long press opens the lasso, summary, voice, agent home and new tab menu. The address pill and Sid button use Liquid Glass."
 },
 {
  "date": "2026-12-08",
  "version": "1.9.0",
  "kind": "new",
  "area": "ios",
  "title": "The normal browser follows the design prototype, like Android",
  "note": "The iOS screens are the Android ones in SwiftUI, from the same prototype CSS: the address pill and toolbar with hide-on-scroll, pill swipes and long-press menus, the new tab page, the tab switcher, the page menu, link, share and site sheets, the suggestion list and find bar, prompts, the library and the settings, all on the design's palette, icons and tiles, with one shared bottom sheet and one shared window-inset helper. The pages are hosted as full-screen layers that slide up."
 },
 {
  "date": "2026-12-08",
  "version": "1.8.0",
  "kind": "new",
  "area": "android",
  "title": "The normal browser follows the design prototype",
  "note": "Fixed Sid palette (light, dark, private purple) instead of the wallpaper's colours, the prototype's icon set, site tiles and sample pictures, and every browser screen redrawn from its CSS: the address pill and toolbar, the new tab page, the tab switcher, the page menu, link, share and site sheets, the suggestion list, find bar, prompts, the library and the settings. The error page of the bridge has the same look. The toolbar stays at the bottom when the address bar is on top."
 },
 {
  "date": "2026-12-08",
  "version": "1.7.1",
  "kind": "fix",
  "area": "cdp",
  "title": "Attach Playwright to a running Sid through a bridge that types its tabs as pages",
  "note": "Chromium reports a page that is in no tab strip as type \"other\", which is all of Sid's tabs: Playwright detaches from such a target for good (no pages, or a page whose url() is ''), and a tab opened by `sid open --new-tab` while attached never became a page event. Target.createTarget made a Chrome window that Sid's stray handler then closed."
 },
 {
  "date": "2026-12-08",
  "version": "1.7.0",
  "kind": "new",
  "area": "android",
  "title": "Pill address bar, hide-on-scroll bars and tab/edge swipes",
  "note": "The browser now follows the prototype's phone chrome: a centred address pill above a five-button toolbar (or on top, a setting), bars that slide away while reading with a small pill to bring them back, swipe the pill sideways to change tab (past the last is a new tab) or up for the tab grid, long press it for copy/share/paste, long press back for the page list and tabs for a menu with undo on close, and edge swipes for back/forward. The agent demo no longer has its own launcher icon, so running the app opens the browser."
 },
 {
  "date": "2026-12-08",
  "version": "",
  "kind": "fix",
  "area": "launch",
  "title": "Read DevTools readiness over HTTP/1.1",
  "note": "`sid launch --cdp` asked `/json/version` over HTTP/1.0, which Chromium's DevTools server refuses (\"Cannot handle request with protocol: HTTP/1.0\"), so every launch with --cdp timed out after 60 s and quit the Sid it had started. The probe now speaks HTTP/1.1 with `Connection: close` and reads the body to its Content-Length, since the server may keep the connection open. The test's fake server now behaves the same way."
 },
 {
  "date": "2026-12-08",
  "version": "1.6.1",
  "kind": "fix",
  "area": "ios",
  "title": "Agent home polish after the first simulator build",
  "note": "The panes, dock and home root were tightened once everything was in place: the slide on a pass now locks the pager while it is dragged, and the pane width, keyboard lift and drag details of the dock, today and missions views were adjusted. The whole app builds for the iOS simulator and the agent home opens there with the launch argument -sidAgentDemo."
 },
 {
  "date": "2026-12-08",
  "version": "1.6.0",
  "kind": "new",
  "area": "ios",
  "title": "Agent mode home UI as a demo, the SwiftUI port of the Android one",
  "note": "The whole agent home in SwiftUI, UI only with fake data and English copy, the same screens and behaviours as the Android demo: Today, Sid and Missions (swiped on a phone, side by side on a wide screen), the morphing dock and composer, mission passes with slide to hand off, the connection map with cut and pull gestures, the sheets, the lock screen preview and a review index. It lives in apps/ios/SID/UI/Agent (27 files, each under 500 lines)."
 },
 {
  "date": "2026-12-08",
  "version": "",
  "kind": "new",
  "area": "android",
  "title": "Update gradle wrapper properties for version 8.14.3",
  "note": ""
 },
 {
  "date": "2026-12-08",
  "version": "1.5.0",
  "kind": "new",
  "area": "agent",
  "title": "Read and call a site's own API, learned from its pages' requests",
  "note": "What Sid did for Notion through code of its own, a run now does for any site through the page in view: it reads how the site's scripts ask the site for what they need, and asks the same way."
 },
 {
  "date": "2026-12-08",
  "version": "1.3.0",
  "kind": "new",
  "area": "agent",
  "title": "Paste writes Markdown as an editor's own blocks, and finds words to replace",
  "note": "The paste action wrote prose and one table. A record for a site's editor went through a tool of that site instead, a call at a time."
 },
 {
  "date": "2026-12-08",
  "version": "1.2.4",
  "kind": "fix",
  "area": "agent",
  "title": "See a model call that stopped writing, and make it once more",
  "note": "A benchmark run ended at its eighth step: Claude Code wrote its start, some thinking and part of a message, then nothing for 180 s, and the call was not made again because it had been slow. The same prompt, sent again with the same flags, answered in 4 to 5 s each time."
 },
 {
  "date": "2026-12-08",
  "version": "1.2.3",
  "kind": "fix",
  "area": "android",
  "title": "Scroll the missions pane to the section a scene is about",
  "note": "The \"Finished\" and \"Scheduled & watching\" demo scenes opened at the top of the pane, so the list they are about was below the fold. The pane now scrolls to that section once, and the \"See schedules\" chip does the same."
 },
 {
  "date": "2026-12-08",
  "version": "1.2.2",
  "kind": "fix",
  "area": "android",
  "title": "Agent home details found by rendering the screens",
  "note": "Rendered every scene offscreen with Compose Desktop and fixed what showed: the user bubble now wraps its text (it was always 84% wide), the dock and the connection map hide what is under them better (no backdrop blur on Android), the drop target for a dragged to-do is 26dp instead of 26px, the mission thumbnails use the dark palette, \"used 1 time\" is singular, and the Agent mode card uses the Sid mark."
 },
 {
  "date": "2026-12-08",
  "version": "1.2.1",
  "kind": "new",
  "area": "android",
  "title": "Agent mode home UI, whole design as a demo",
  "note": "Second batch of the Compose port of the agent home: the home root (sky, top bar, pager, wide layout, scrim, leash popover, toast, flying to-do), the sheets (node card, memory list and edit, when and where with the Mac mock, mission record, first run, gesture guide, three modes), the full-size connection map with cut and pull gestures, the lock screen preview, and AgentDemoActivity with a review index."
 },
 {
  "date": "2026-12-08",
  "version": "",
  "kind": "new",
  "area": "android",
  "title": "Agent mode home UI, first batch (demo only, 1.2.0)",
  "note": "Jetpack Compose port of the agent home from the design prototype, UI only with fake data and English copy. This batch adds the state holder and demo behaviours, the Sid pane (hero constellation, status line, thread), the Today river with drag-to-orb, the Missions pane with its decision / choose / blocked / running / scheduled / finished cards, and the morphing dock with the composer. English strings are inline for now."
 },
 {
  "date": "2026-12-08",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Enhance workspace management with renaming and improved tab handling",
  "note": ""
 },
 {
  "date": "2026-12-08",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Increase maximum Markdown character limit for page rendering",
  "note": ""
 },
 {
  "date": "2026-12-08",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Update Notion session handling to improve response structure and add tests for partial results",
  "note": ""
 },
 {
  "date": "2026-12-08",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement copy functionality in the agent panel and add task timer",
  "note": ""
 },
 {
  "date": "2026-12-08",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Update Notion session handling to use WRITE_ENDPOINT and improve error reporting",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Enhance Notion session handling with improved search functionality and tests",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement web app launcher functionality and associated tests",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement update and routine recording features",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement apply_operation for handling various settings actions",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Enforce file size limits and splitting rules across codebase",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Integrate Notion API for enhanced functionality",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement tab management and actions in the agent",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Enhance agent execution and options handling",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "1.1.1",
  "kind": "fix",
  "area": "ci",
  "title": "Rustfmt, clippy chunks_exact and CRLF golden file",
  "note": "CI on the PR failed in three places, none of them a change in behaviour:"
 },
 {
  "date": "2026-12-07",
  "version": "1.1.0",
  "kind": "new",
  "area": "",
  "title": "Add sid launch, status and quit for tests and agents",
  "note": "`sid launch` starts a Sid of its own for a program to drive, the way Playwright's command does for its browser, except that Sid is the only browser that ever runs: it starts this executable and never looks for or downloads Chrome or Chromium."
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Ensure window origin lies on whole points to prevent trembling on Retina screens",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Add versioning guidelines to policy and agents documentation",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Update documentation and improve approval handling in browser runs",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "Update cargo-lock-sha256 in THIRD_PARTY.md",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "Open the profile picker on the screen of the window that asked for it",
  "note": "A new picker was always centered on the main display, so with Sid on another screen \"Add Profile…\" and \"Manage Profiles…\" opened a window where the person was not looking. It opens on the display of the window that asked for it now. The write-up of the fifth report names this with the other two defences."
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Lay out the site panel as Chrome's page information",
  "note": "The panel behind the address bar's button was a flat list: the certificate in lines, Copy Address, Copy Clean Link, a QR code, and a row per permission that cycled Ask, Allow and Block. It now has the host as its title and rows for the connection, the permissions that were allowed or blocked (each with a switch, and a row that resets them), the cookies of the site and the settings of the site. The connection and the cookies open pages of their own, with a way back. The copy and QR rows are not in the panel any more; the page menu, the address bar's menu and the page's context menu have them."
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "Bring the profile picker to the front and offer profiles in the menu",
  "note": "\"Add Profile…\" and \"Manage Profiles…\" gave the keyboard back to the page just before the picker opened, and the picker was only ordered to the front, which leaves a window that was minimized in the Dock. The menu now goes without refocusing the page, and the picker is brought to the front (out of the Dock, with Sid unhidden) once the click is handled and again a moment later."
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "Ask for the camera and microphone when the page, not Sid's window, has the key",
  "note": "A page of Chrome style on the Mac is a window of its own over Sid's. A click in the page, such as Meet's \"Use microphone and camera\", makes that window the key window, so `is_window_active` of Sid's window was false and the request was refused before the person was asked; Meet's button did nothing and the site's camera and microphone stayed on \"Ask\". The window now also counts a page that has the keyboard (`Engine::page_has_keyboard`)."
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "Show the media button only for pages that have media",
  "note": "The page script reported \"nothing is playing\" once on every page load, and the window took any report as a page with media, so the toolbar's media button was always there. The script now reports only what has played (playing, or paused part way) and says so with `active`; a page with neither is dropped from the button's list and leaves Now Playing. A navigation inside a single-page app makes the script say again what it has, since the window forgets a tab's media when its address changes."
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "Update .DS_Store to reflect changes in binary data",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "Update Common.xcconfig to clarify architecture settings for Simulator builds",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "The Store script survives a node it cannot read and tells the log",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "Windows Chromium makes after an install become tabs of Sid's; Store label probe",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "Say in the diagnostics log why a Store page's words are left alone",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "The docked tools take the keyboard from Sid's window, not from the page's",
  "note": "A page of Chrome style is a window of its own and has the keyboard after a click in it; the tools' view lives in Sid's window and could not take it."
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "DevTools shim never installed, keys went to a deaf view, Store words reported",
  "note": "From the owner's second run (diagnostics.log):"
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Add Korean translation for approval wait message and enhance document approval logic",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "First-run bugs (popup quit, find, blank DevTools diagnostics) and their write-up",
  "note": ""
 },
 {
  "date": "2026-12-07",
  "version": "",
  "kind": "new",
  "area": "sync",
  "title": "Implement transactional access for synced logins and addresses",
  "note": ""
 },
 {
  "date": "2026-12-06",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "Make the first real CEF build run through, and refresh the notices",
  "note": "Found while building the codec-enabled CEF 158 with Sid's engine patches for the first time (compile 16:51-20:02, link about 21 minutes, distrib, install and verify passed):"
 },
 {
  "date": "2026-12-06",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Extension actions through the engine API, comparison docs and scores, manual-checks page",
  "note": "Snapshot of the working tree before the codec/engine-patch build starts. Compiles together; unit tests passed per crate when stream Z ran them (browser-core 288, desktop 517, engine-cef 123, account 64, mobile-bridge 68, memory-vault 53, platform-windows 57, platform-linux 48, tor-host 48, proxy-relay 6, packaging 195). Known failing test: agent-home `bundled_avatar_animations_decode_all_frames` (a debug_assert in image-webp 0.2.5, debug builds only). `cargo fmt --check` still differs in about 15 files of crates/desktop that another agent is editing. Nothing was run in the app."
 },
 {
  "date": "2026-12-06",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Engine patches for the custom CEF 158 build and the fingerprint-protection setting",
  "note": "Snapshot of the working tree. The patches were checked against the public CEF/Chromium 158 source (`check_patches.py` passes for macOS, Windows and Linux); nothing was compiled as a Chromium build and nothing was run in the app."
 },
 {
  "date": "2026-12-06",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Scheduled agent runs, record and replay, mouse gestures and the Tor window",
  "note": "Snapshot of the working tree. Compiles together (`cargo check --tests` over the workspace crates); nothing was run in the app. Known failing test: `locale::coverage` lists Korean texts that the send-tab and account-tabs screens (another stream) have not translated yet."
 },
 {
  "date": "2026-12-06",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Resource limits, collections, annotations, web apps, Windows/Linux integration and release tooling",
  "note": "Snapshot of the working tree while the scheduled-run, Tor, engine-patch and server streams are still editing. Everything compiled together (`cargo check --tests` over browser-core, engine-cef, desktop, mobile-bridge, account, platform-windows, platform-linux, proxy-relay, memory-vault, agent-home). Nothing was run in the app. Known failing test: `locale::coverage` lists Korean texts that other streams (Tor window, send-tab) have not translated yet."
 },
 {
  "date": "2026-12-06",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "IP protection, send-tab, mobile account screens and engine-patch tooling, with the other streams' work in progress",
  "note": "Snapshot of the working tree while several streams are still editing. Everything compiled together at 14:35 (`cargo check --tests` over browser-core, engine-cef, desktop, mobile-bridge, account, platform-windows, platform-linux, proxy-relay, memory-vault, agent-home). Unit tests were not rerun for this commit and nothing was run in the app."
 },
 {
  "date": "2026-12-06",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement macOS speech recognition support",
  "note": ""
 },
 {
  "date": "2026-12-06",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement unattended task execution and scheduling",
  "note": ""
 },
 {
  "date": "2026-12-06",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Add sensitivity detection for sensitive controls and fields",
  "note": ""
 },
 {
  "date": "2026-12-06",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement gaps decision",
  "note": ""
 },
 {
  "date": "2026-12-06",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Korean Settings pages and a first-run setup window",
  "note": ""
 },
 {
  "date": "2026-12-05",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Enhance talk module with JSON parsing and improve test coverage for Korean localization",
  "note": ""
 },
 {
  "date": "2026-12-05",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Enhance browser comparison documentation with new features and updates",
  "note": ""
 },
 {
  "date": "2026-12-05",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Add read aloud functionality for web pages",
  "note": ""
 },
 {
  "date": "2026-12-05",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Enhance shield reporting and tallying functionality",
  "note": ""
 },
 {
  "date": "2026-12-05",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Add search field functionality and localization for tab search",
  "note": ""
 },
 {
  "date": "2026-12-05",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Enhance window capture settings for macOS and Windows",
  "note": ""
 },
 {
  "date": "2026-12-05",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Self-update for packaged builds, and a mobile bookmark and history library",
  "note": "Unfinished work from the platform-parity branch, committed as it was found so that it can be merged. The mobile apps are not built or run here."
 },
 {
  "date": "2026-12-05",
  "version": "",
  "kind": "fix",
  "area": "settings",
  "title": "Cap the wait for a switch to finish sliding",
  "note": "The in-place redraw waits for the switch's CSS transition so the slide is not cut off. A page that is not being drawn does not advance animations, so an unbounded wait could hold the redraw up. Wait at most 400 ms."
 },
 {
  "date": "2026-12-05",
  "version": "",
  "kind": "new",
  "area": "settings",
  "title": "Implement in-place content loading and enhance settings navigation",
  "note": ""
 },
 {
  "date": "2026-12-05",
  "version": "",
  "kind": "fix",
  "area": "tabs",
  "title": "Adjust minimum active tab width to ensure title visibility and add tests for tab layout",
  "note": ""
 },
 {
  "date": "2026-12-05",
  "version": "",
  "kind": "fix",
  "area": "tabs",
  "title": "Prevent crash on tab drag release by managing global state",
  "note": ""
 },
 {
  "date": "2026-12-05",
  "version": "",
  "kind": "new",
  "area": "control",
  "title": "Let other programs use Sid through the sid command and MCP",
  "note": "Page commands named as sid-browser's (open, tab, map, find, read, shot, click, fill, type, press, select, check, scroll, wait, back, forward, reload) and an MCP server (sid mcp) with its tool names, over an owner-only socket in the data folder. Off by default (Settings > Command Line > Let other programs use Sid); Sid asks before each new program (found by walking up from the connecting process to its app), keeps always-allowed programs with Remove, shows a bar with Stop while one is connected, and never reaches private windows or its own pages. Exit codes and --json output follow sid-browser."
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "import",
  "title": "Keep the other browser's bookmark folders when importing",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "locale",
  "title": "Korean settings navigation, page titles and panel header",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "bookmarks",
  "title": "Folders inside folders and a bookmark manager to arrange them",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "panel",
  "title": "Bookmarks, reading list and history in the side panel",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "pages",
  "title": "Preview a link beside the page",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "privacy",
  "title": "Per-profile browser identity and time zone",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "keys",
  "title": "Change the keys of the browser's main commands",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "agent",
  "title": "Give the agent other tabs to read as context",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "agent",
  "title": "List an answer's sources under it",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "agent",
  "title": "Run history with each step and its screen",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "agent",
  "title": "Draw pictures through OpenAI's images API too",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "a11y",
  "title": "Describe an image with the agent from the page menu",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "agent",
  "title": "Send model calls to a local OpenAI-compatible server",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "media",
  "title": "Control media playing in any tab from the toolbar",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "passwords",
  "title": "Check saved passwords against known breaches (k-anonymity)",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "passwords",
  "title": "Keep verification-code keys and copy or fill one-time codes",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "privacy",
  "title": "Delete cookies, site data, caches and history when Sid quits",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "menus",
  "title": "Video and audio items in the page menu",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "pages",
  "title": "Hide page elements per site and highlight the focused object",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "autofill",
  "title": "Suggest saved sign-ins, cards and addresses when a field gets focus",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "toolbar",
  "title": "Choose which buttons the toolbar shows",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "policy",
  "title": "URL block and allow lists and nine more administrator policies",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "a11y",
  "title": "Honor Reduce motion in Sid's own interface",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "import",
  "title": "Import Firefox bookmarks and history; read browser databases from a copy",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "privacy",
  "title": "Lock private windows in the background until Touch ID unlocks them",
  "note": "Also commits the AI-off and save-password preferences a window changes, which Profile::apply_changes left out."
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "passwords",
  "title": "Copy, show, export and import saved passwords behind Touch ID",
  "note": "Also repairs four doc lines an earlier script left with a literal \\g<1>."
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "https",
  "title": "Warn and offer HTTP when HTTPS-first cannot reach a site",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "site-info",
  "title": "Show the certificate and connection in the site panel",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "save",
  "title": "Save a page as one MHTML file",
  "note": "The page's right-click menu gets Save Page as Single File…: Sid asks where to save, has Chromium serialize the page with its images and styles (Page.captureSnapshot as MHTML) and writes it there. Save As still downloads the address again."
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "bookmarks",
  "title": "Export bookmarks to an HTML file other browsers import",
  "note": "sid://settings/bookmarks gets Export bookmarks, which asks where to save and writes the profile's bookmarks in the Netscape bookmark format (browser_core::bookmarks_html): folders as H3 headings with their pages under them, titles and addresses escaped."
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "passwords",
  "title": "Mark weak and reused saved passwords",
  "note": "Settings > Sign-ins marks each saved password that is shorter than 8 characters, among the first ones guessed, of one kind of character, or used for another saved sign-in, and counts those to change. It is judged on this computer when the store's summaries are made; no breach list is checked."
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "capture",
  "title": "Capture the visible page or the whole page as a PNG",
  "note": "The page's right-click menu gets Capture Page and Capture Full Page. Sid asks Chromium for a PNG through the page's DevTools session (the whole page uses Page.getLayoutMetrics' content size, up to 16,384 px tall), saves it in the downloads folder under a dated name no file there has, and offers Show in Finder. Nothing leaves the computer."
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "menus",
  "title": "Spelling suggestions, translate a selection, Google Lens",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Copy link to highlight, block autoplay, opt-in remote debugging",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "fix",
  "area": "ui",
  "title": "Wire up or hide the screens that did nothing",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "locale",
  "title": "Korean menus and bars, chosen in Settings or by the system",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "ai",
  "title": "A per-profile AI off switch, and a Read only agent permission",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "passwords",
  "title": "Offer to save sign-ins and a strong password for new ones",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "downloads",
  "title": "Pause, resume, cancel, retry, open; ask before keeping risky files",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "shortcuts",
  "title": "Bind the shortcuts menus show; hard reload, ⌘1-9, back list",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "history",
  "title": "Keep 10,000 pages in their own file; demo data only on request",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "popups",
  "title": "Keep window.opener by adopting page popups as tabs (macOS)",
  "note": "on_before_popup cancelled every popup and opened its address as a new tab, so sign-in and payment popups lost window.opener."
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "fix",
  "area": "translation",
  "title": "Send page text through the profile's proxy relay",
  "note": "Page translation called Google Translate straight from this computer even in a profile with a proxy, exposing the real IP with the page's text."
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "fix",
  "area": "desktop",
  "title": "Wire the single-instance launch handoff so the crate builds",
  "note": "feat/fill-gaps-ai added app/instance.rs and a launches parameter to poll_engine, but never declared the module or passed the receiver, so the desktop crate did not compile. Declare the module, claim the running instance before CEF starts, open the first launch through command_line::Launch, keep Sid running on Windows, and enable the windows-sys features the pipe and keeper code use."
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Enhance tab management with group renaming and improve error handling in tab operations",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Add crash restore and recently closed functionality; enhance tab transfer with screen position handling",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement background app support for Windows and macOS",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Add media and notifications modules for macOS support",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement fill gaps",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "fix",
  "area": "",
  "title": "Replace magic number with constant for phase calculation in seed_nodes",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement undo and redo functionality in address bar",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "proxy-relay",
  "title": "Implement proxy relay functionality with SOCKS5 and HTTP support",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "fix",
  "area": "sidebar",
  "title": "Match the key card icons to 2.75.1 and fix the composer width test",
  "note": "The key and the link arrow on the no-key card were smaller than the reference's; both are redrawn at its sizes."
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "sidebar",
  "title": "Add model picker for searchable list of OpenRouter models",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement address bar and browser functionalities",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement energy saver feature and integrate block crate",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Add model picker dialog and functionality",
  "note": ""
 },
 {
  "date": "2026-12-04",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Add capture exclusion feature for Windows",
  "note": ""
 },
 {
  "date": "2026-12-03",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Add multiple screenshots for agent functionality demonstration",
  "note": ""
 },
 {
  "date": "2026-12-03",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement live agent functionality with question handling and mission management",
  "note": ""
 },
 {
  "date": "2026-12-03",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Update built-in page routing and settings references",
  "note": ""
 },
 {
  "date": "2026-12-03",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Integrate agent configuration and settings management",
  "note": ""
 },
 {
  "date": "2026-12-03",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement sidebar agent input handling and rendering",
  "note": ""
 },
 {
  "date": "2026-12-03",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Add profile management and selection features",
  "note": ""
 },
 {
  "date": "2026-12-03",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement native popup menus for bookmarks, tabs, and pages",
  "note": ""
 },
 {
  "date": "2026-12-03",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Add new agent home module and context menu functionality",
  "note": ""
 },
 {
  "date": "2026-12-02",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement workspace management and enhance tab organization",
  "note": ""
 },
 {
  "date": "2026-12-02",
  "version": "",
  "kind": "new",
  "area": "",
  "title": "Implement cross-platform PageHost for CEF integration",
  "note": ""
 }
];
