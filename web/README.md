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
| `components/hero/` | the hero and its scripted agent demo |
| `components/sections/` | one file per page section |
| `components/legal/` | the frame the policy pages share (header, list of parts, footer) |
| `lib/` | small helpers: theme, reduced motion, the `/v1/info` hook, CSS variable helper |

Server components must not import `lib/motion.ts` (a client hook); `lib/css.ts` is the pure helper both sides use.

Pages other than the home page are exported as folders (`trailingSlash: true` gives `out/privacy/index.html`), because
nginx looks up `$uri` and `$uri/` only. Link to them with the trailing slash (`/privacy/`); `/privacy` redirects there.

The privacy policy states facts about Sid and the account service (what the server keeps, retention, which outside
services each feature contacts). When one of those changes, in this repository or in Sid's, change the policy and its
date in the same pull request.

Code files stay at or under 500 lines (`AGENTS.md`).
