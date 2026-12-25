# Sid landing page

The public page of https://helpmesid.com: Next.js (App Router), exported as static files (`output: "export"`),
so the server only needs nginx. Fonts are bundled from npm (`@fontsource-variable/*`), there is no analytics and no
request leaves the origin; the only calls are `GET /v1/info` to the sync service (the footer status) and the two
`latest*.json` files under `/downloads/`.

```sh
npm ci
npm run dev          # http://localhost:3000
npm run build        # writes the site to out/
npm run typecheck
```

Deploy: pushing a change under `web/` to `main` runs `.github/workflows/deploy-site.yml`, which publishes `out/` on the
VPS (see `docs/deploy-vps.md`). Nothing here needs a database.

## Layout

| Path | Holds |
|---|---|
| `app/layout.tsx` | document shell: metadata, menu, footer, structured data |
| `app/page.tsx`, `app/{showcase,benchmarks,compare,security,developers,download}/` | one folder per page of the menu; `/security/` is privacy and sync |
| `app/journal/`, `content/journal/` | the field notes: one Markdown file each, which also enters the sitemap and gets a share picture |
| `app/account/`, `components/account/`, `lib/account/` | the account page (`/account/`): sign in, recovery key, devices, sign out, delete |
| `public/sid-account/` | Sid's account key code as WebAssembly (`sid-account.wasm`, built from the Sid repository), the worker that runs it, and `BUILD.json` |
| `app/privacy/`, `app/terms/`, `app/changelog/` | the policies and the changelog, linked from the footer |
| `app/robots.ts`, `app/sitemap.ts`, `app/og/` | what search engines and link previews read |
| `app/styles/` | the stylesheet, split by area and imported by `globals.css` |
| `components/sidwindow/` | the Sid window that runs the errands on the home page and `/showcase/` |
| `components/diagrams/` | the moving explanations: the agent's loop, a synced record, the keys |
| `instrumentation-client.ts`, `lib/translators.ts` | what keeps a page working while a browser translates it |
| `content/` | `benchmarks.json`, `downloads.json`, `changelog.json` |

Pages other than the home page are exported as folders (`trailingSlash: true` gives `out/privacy/index.html`), because
nginx looks up `$uri` and `$uri/` only. Link to them with the trailing slash (`/privacy/`); `/privacy` redirects there.

The privacy policy states facts about Sid and the account service (what the server keeps, retention, which outside
services each feature contacts). When one of those changes, in this repository or in Sid's, change the policy and its
date in the same pull request. The same holds for the claims on `/security/` and `/compare/` (`lib/compare.ts`, whose
cells are dated).

Code files stay at or under 500 lines (`AGENTS.md`).

## The Sid window

`components/sidwindow/` draws Sid for Mac at its own size (1440 wide) and scales it. Sizes, colors, words and glyphs
are taken from `sid/crates/design-tokens` and `sid/crates/desktop`; the font is Figtree (`public/fonts/figtree/`). The
errands are scripts (`scripts.ts`) on made-up sites, people and brands; nothing is loaded from elsewhere. When the
app's window changes, change the matching file here.

The Sid mark and the site's icon come from the Sid repository: after they change, run `node scripts/preview-assets.mjs`
(with `../sid` beside this repository) and commit what it writes.

## Pages a browser translates

Google's and Edge's translators rearrange the page behind React's back. `lib/translators.ts` says how, and holds the
guard that keeps React from giving up the page; `instrumentation-client.ts` runs it before React starts. What the page
then says is up to the components: text that changes stands alone in its element, as one string, because beside other
text or elements the old words would stay. The Sid window asks not to be translated (`translate="no"`).

`tests/translated.test.mjs` runs the site's moving parts on a translated page. Add new ones there.

## Benchmarks and downloads

`python scripts/benchmarks.py` writes `content/benchmarks.json` from the Sid checkout's `bench/history` and published
tables. A score on the site is the best Sid has recorded on that test (a later, lower record does not replace it) and is always shown
with the number of tasks judged.

`content/downloads.json` is what the download page shows until the server's `latest.json` and `latest-windows.json`
answer. A release is uploaded by `deploy/vps/upload-release.sh`, Windows files included when it has them;
`deploy/vps/upload-windows.ps1` puts up a Windows setup program on its own, leaving the Mac release as it is.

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
