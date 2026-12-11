import type { NextConfig } from "next";

// The page is plain HTML after the build (`out/`), so nginx serves it and the VPS needs no Node process.
const config: NextConfig = {
  output: "export",
  images: { unoptimized: true },
  reactStrictMode: true,
};

export default config;
