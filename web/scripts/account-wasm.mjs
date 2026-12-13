// Builds Sid's account key code for the browser and puts it where the /account/ page loads it.
//
// The module is the Sid repository's `crates/account-web` (the same `account::crypto` the apps use) compiled to
// WebAssembly. Run this with the Sid repository beside this one (`../sid`), after the account crate changes, and commit
// what it writes: public/sid-account/sid-account.wasm and BUILD.json (which Sid version and commit it came from, and
// the file's SHA-256, so anyone can rebuild it and compare).
//
//   node scripts/account-wasm.mjs
//
// It needs the wasm32-unknown-unknown target (`rustup target add wasm32-unknown-unknown`).

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const web = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const sid = path.resolve(web, "../../sid");
const out = path.join(web, "public/sid-account");

const run = (command, args, options = {}) => execFileSync(command, args, { cwd: sid, encoding: "utf8", ...options });

// getrandom reaches the page's crypto.getRandomValues through its custom backend (crates/account-web/src/wasm.rs).
run("cargo", ["build", "-p", "account-web", "--target", "wasm32-unknown-unknown", "--release", "--locked"], {
  env: { ...process.env, RUSTFLAGS: '--cfg getrandom_backend="custom"', CARGO_INCREMENTAL: "0" },
  stdio: "inherit",
});

const target = JSON.parse(run("cargo", ["metadata", "--no-deps", "--format-version", "1"])).target_directory;
const bytes = fs.readFileSync(path.join(target, "wasm32-unknown-unknown/release/account_web.wasm"));
fs.mkdirSync(out, { recursive: true });
fs.writeFileSync(path.join(out, "sid-account.wasm"), bytes);

const version = /^version = "([^"]+)"/m.exec(fs.readFileSync(path.join(sid, "Cargo.toml"), "utf8"))?.[1];
const commit = run("git", ["rev-parse", "HEAD"]).trim();
const dirty = run("git", ["status", "--porcelain", "--", "crates/account", "crates/account-web", "Cargo.lock"]).trim();
const build = {
  crate: "crates/account-web",
  sid_version: version,
  sid_commit: commit,
  sid_dirty: dirty.length > 0,
  sha256: createHash("sha256").update(bytes).digest("hex"),
  bytes: bytes.length,
};
fs.writeFileSync(path.join(out, "BUILD.json"), `${JSON.stringify(build, null, 2)}\n`);
console.log(`wrote public/sid-account/sid-account.wasm (${bytes.length} bytes) from Sid ${version} ${commit.slice(0, 7)}`);
if (build.sid_dirty) console.warn("the account crates have uncommitted changes: commit them in Sid and build again");
