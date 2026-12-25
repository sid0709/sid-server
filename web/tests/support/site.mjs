// The site's own components in Node: Next's compiler turns their TypeScript and JSX into code Node runs, and
// stylesheets count for nothing.

import { readFileSync } from "node:fs";
import { createRequire } from "node:module";

/** `require` as from the site's folder: `site("./components/site/SyncStatus")`, `site("react")`. */
export const site = createRequire(new URL("../../package.json", import.meta.url));

const { loadBindings, transformSync } = site("next/dist/build/swc");
await loadBindings();

function compile(module, filename) {
  const { code } = transformSync(readFileSync(filename, "utf8"), {
    filename,
    jsc: {
      parser: { syntax: "typescript", tsx: filename.endsWith(".tsx") },
      target: "es2022",
      transform: { react: { runtime: "automatic" } },
    },
    module: { type: "commonjs" },
  });
  module._compile(code, filename);
}

Object.assign(site.extensions, { ".ts": compile, ".tsx": compile, ".css": () => {} });
