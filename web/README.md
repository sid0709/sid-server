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
| `app/account/`, `components/account/`, `lib/account/` | the account page (`/account/`): create an account, sign in, recovery key, devices, sign out, delete |
| `public/sid-account/` | Sid's account key code as WebAssembly (`sid-account.wasm`, built from the Sid repository), the worker that runs it, and `BUILD.json` |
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

## Account page

`/account/` lets people create a Sid account or sign in without the app. The keys are made in the browser by Sid's own
code: `public/sid-account/sid-account.wasm` is the Sid repository's `crates/account-web` (the apps' `account::crypto`)
compiled to WebAssembly, run off the page's thread by `public/sid-account/worker.js`. The password goes into the module
and never into a request; the page sends what the module hands it (`lib/account/flows.ts`, in the order of
`docs/protocol.md`). A session made here is narrowed to the `account` scope at once and kept in the tab's
sessionStorage, so the website can manage the account and its devices but never read synced data.

After the account crate changes in Sid, rebuild the module with `node scripts/account-wasm.mjs` (Sid beside this
repository, the `wasm32-unknown-unknown` target installed) and commit `public/sid-account/`; `BUILD.json` names the Sid
commit and the file's SHA-256. `interop/tests/web_account.rs` sends the module's requests to the real service and opens
the result with the app's library.

The page needs `'wasm-unsafe-eval'` in the site's Content-Security-Policy (`deploy/vps/nginx-browser-routes.conf`).
That header is installed by `deploy/vps/bootstrap.sh`, not by the site's deploy: after changing it, run bootstrap
again on the VPS (`docs/deploy-vps.md`). Until then the page says the key code cannot run and points to the app.
