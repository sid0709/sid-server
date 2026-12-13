# Sid landing page

The public page of https://browser.acornapply.com: Next.js (App Router), exported as static files (`output: "export"`),
so the server only needs nginx. Fonts are bundled from npm (`@fontsource-variable/*`), there is no analytics and no
request leaves the origin; the only call is `GET /v1/info` to the sync service on the same host, which fills the
"Sync" card and the footer status.

```sh
npm ci
npm run dev          # http://localhost:3000 (the sync card says "not reachable" without a service on /v1/info)
npm run build        # writes the site to out/
npm run typecheck
```

Deploy: pushing a change under `web/` to `main` runs `.github/workflows/deploy-site.yml`, which publishes `out/` on the
VPS (see `docs/deploy-vps.md`). Nothing here needs a database.

## Layout

| Path | Holds |
|---|---|
| `app/layout.tsx`, `app/page.tsx` | document shell (metadata, theme boot script) and the order of the sections |
| `app/privacy/`, `app/terms/` | the privacy policy (`/privacy/`) and the terms of service (`/terms/`), linked from the footer |
| `app/styles/` | the stylesheet, split by area (tokens, hero, demo, sections, legal, responsive, ...) and imported by `globals.css` |
| `components/hero/` | the hero: headline, pitch, background, and the live preview under them |
| `components/sections/` | one file per page section |
| `components/legal/` | the frame the policy pages share (header, list of parts, footer) |
| `components/preview/` | the live previews of Sid for Mac (`mac/`) and iPhone (`phone/`) shown in the hero and the iPhone section, their sample pages and written answers (`demo.ts`) |
| `lib/` | small helpers: theme, reduced motion, the `/v1/info` hook, CSS variable helper |

Server components must not import `lib/motion.ts` (a client hook); `lib/css.ts` is the pure helper both sides use.

Pages other than the home page are exported as folders (`trailingSlash: true` gives `out/privacy/index.html`), because
nginx looks up `$uri` and `$uri/` only. Link to them with the trailing slash (`/privacy/`); `/privacy` redirects there.

The privacy policy states facts about Sid and the account service (what the server keeps, retention, which outside
services each feature contacts). When one of those changes, in this repository or in Sid's, change the policy and its
date in the same pull request.

Code files stay at or under 500 lines (`AGENTS.md`).

## Live previews

The hero (`components/preview/DevicePreview.tsx`, the "Try it" link) shows Sid for Mac (a 1280 × 800 window) or Sid for
iPhone (an iPhone 17 Pro, 402 × 874 pt) as the apps draw them, and the iPhone section shows three iPhone screens (new
tab, tab switcher, Sid's sheet). Sizes, colors and copy are taken from `sid/crates/desktop` (GPUI) and `sid/apps/ios`
(SwiftUI), and each component names the files it follows. Everything answers clicks, but the previews load nothing: they
browse sample pages on `.example` hosts, and Sid's answers are written out in `demo.ts`. Do not put drawn, made-up
browser windows on the page: show these previews instead.

The icons, the Sid mark and the site logos come straight from the Sid repository. After the apps' icons change, run
`node scripts/preview-assets.mjs` (with `../sid` beside this repository) and commit what it writes to
`components/preview/data/` and `public/preview/`. When the apps' layout changes, change the matching preview component.
