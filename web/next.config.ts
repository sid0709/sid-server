import type { NextConfig } from "next";

// The page is plain HTML after the build (`out/`), so nginx serves it and the VPS needs no Node process.
const config: NextConfig = {
  output: "export",
  // Every page other than the home page is written as a folder with an index.html (`out/privacy/index.html`):
  // nginx's `try_files $uri $uri/` (deploy/vps/nginx-browser-routes.conf) finds a folder, not `privacy.html`.
  // /privacy then redirects to /privacy/, which is the address the pages link to.
  trailingSlash: true,
  images: { unoptimized: true },
  reactStrictMode: true,
};

export default config;
