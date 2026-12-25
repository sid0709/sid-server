// The site on a page that a browser translates (lib/translators.ts says what that does to React). Its moving parts run
// on a translated page beside one left alone: neither may break, and both must read the same after every change.

import assert from "node:assert/strict";
import { test } from "node:test";
import { document, edge, google, press } from "./support/page.mjs";
import { site } from "./support/site.mjs";

site("./instrumentation-client");
const { act, createElement } = site("react");
const { createRoot } = site("react-dom/client");
const { ERRANDS } = site("./components/sidwindow/missions");
const load = (path) => site(`./components/${path}`).default;

/** Draws `element` on both pages. `change` does something to both, then translates one and compares them. */
async function twice(translate, element) {
  const [alone, translated] = [0, 1].map(() => document.body.appendChild(document.createElement("div")));
  const roots = [alone, translated].map((place) => createRoot(place));
  const change = async (how) => {
    await act(async () => {
      how();
      await new Promise(setImmediate);
    });
    translate(translated);
    const [now, want] = [translated.textContent, alone.textContent];
    if (now === want) return;
    const at = Math.max(0, [...want].findIndex((letter, i) => letter !== now[i]) - 30);
    assert.fail(`the translated page reads “${now.slice(at, at + 90)}”, not “${want.slice(at, at + 90)}”`);
  };
  const draw = (next) => change(() => roots.forEach((root) => root.render(next)));
  const pressBoth = (words) =>
    change(() =>
      [alone, translated].forEach((place) => {
        const button = place.querySelectorAll("button").find((one) => one.textContent === words);
        assert(button, `there is no button “${words}”`);
        press(button);
      }),
    );
  await draw(element);
  return { alone, translated, change, press: pressBoth };
}

/** The demo as it stands on the landing page, and a clock that both pages keep to. */
async function demo(t, translate) {
  t.mock.timers.enable({ apis: ["setTimeout", "setInterval", "Date"] });
  t.mock.method(Math, "random", () => 0.5);
  const page = await twice(translate, createElement(load("sidwindow/SidShow"), { picker: true, landing: true }));
  /** Lets it play until `done()`. */
  const play = async (done) => {
    for (let time = 0; !done(); time += 40) {
      assert(time < 600_000, "it never got there in ten minutes");
      await page.change(() => t.mock.timers.tick(40));
    }
  };
  return { ...page, play, asks: () => page.alone.querySelector('[data-hot="allow"]') };
}

/** The server's answers, by path. Each is given only when the test says so. */
function server(t, answers) {
  const waiting = [];
  t.mock.method(globalThis, "fetch", (path) => {
    const body = answers()[path];
    assert(body, `nothing answers ${path}`);
    return new Promise((done) => waiting.push(() => done({ ok: true, status: 200, json: async () => body })));
  });
  return () => waiting.splice(0).forEach((answer) => answer());
}

for (const translate of [google, edge]) {
  test(`every errand plays to its end on a page that ${translate.name} translates`, async (t) => {
    const page = await demo(t, translate);
    const inside = page.translated.querySelector(".sw").querySelector("font");
    assert.equal(inside === null, translate === google, "the demo asks to be left alone");
    // They follow one another, and the first starts again after the last.
    for (const { reply } of Object.values(ERRANDS)) {
      await page.play(() => page.asks() || page.alone.textContent.includes(reply));
      if (page.asks()) await page.press("Allow for this task");
      await page.play(() => page.alone.textContent.includes(reply));
      await page.play(() => !page.alone.textContent.includes(reply));
    }
    assert.equal(page.alone.querySelector('[aria-pressed="true"]').textContent, ERRANDS.meet.chip);
  });

  test(`the demo does what a visitor asks on a page that ${translate.name} translates`, async (t) => {
    const page = await demo(t, translate);
    const wait = async (ms) => {
      const end = Date.now() + ms;
      await page.play(() => Date.now() >= end);
    };
    await page.play(() => page.alone.textContent.includes("Take over"));
    const presses = ["Take over", "Give back to Sid", "Pause", "Play", "Zoom in on agent", "Show full browser"];
    presses.push("Stop", "Hide the steps", "Show all 4 steps", "Replay");
    for (const words of presses) {
      await page.press(words);
      await wait(1500);
    }
    await page.play(page.asks);
    await page.press("Don’t allow");
    await page.play(() => page.alone.textContent.includes("I did not save it."));
    for (const key of ["form", "trip", "research"]) {
      await page.press(ERRANDS[key].chip);
      await wait(9000);
    }
  });

  test(`the landing page's tables follow the visitor on a page that ${translate.name} translates`, async () => {
    const benchmarks = await twice(translate, createElement(load("landing/Benchmarks")));
    await benchmarks.press("First attempt");
    assert.match(benchmarks.alone.textContent, /First attempts include all tasks/);
    const comparison = await twice(translate, createElement(load("landing/Comparison")));
    const before = comparison.alone.textContent;
    await comparison.press("All features");
    assert.notEqual(comparison.alone.textContent, before);
  });

  test(`what the server says takes its place on a page that ${translate.name} translates`, async (t) => {
    const file = { version: "99.0.0", sha256: "0".repeat(64), size: 123_000_000, date: "2030-01-02" };
    const answer = server(t, () => ({ "/downloads/latest.json": file, "/downloads/latest-windows.json": file }));
    const downloads = await twice(translate, createElement(load("download/DownloadPanels")));
    await downloads.change(answer);
    assert.match(downloads.alone.textContent, /Version 99\.0\.0/);
  });

  test(`the account page follows the account on a page that ${translate.name} translates`, async (t) => {
    const states = [
      { keys: false, used: 2048, last: 1.7e9, deletion: { status: "waiting", expires_at: 1.8e9 } },
      { keys: true, used: 9_000_000, last: 1.75e9, deletion: { status: "scheduled", due_at: 1.8e9 } },
      { keys: false, used: 2048, last: 1.7e9, deletion: { status: "waiting", expires_at: 1.8e9 } },
      { keys: true, used: 0, last: 1.75e9, deletion: null },
    ];
    let now = 0;
    const answer = server(t, () => {
      const { used, last, ...rest } = states[now];
      const quota = { used, limit: 1e9 };
      const device = { id: "d", name: "Sid website", platform: "web", current: true, last_seen_at: last };
      return {
        "/v1/account": { email: "a@example.com", created_at: 1.6e9, password: false, quota, ...rest },
        "/v1/devices": { devices: [device] },
        "/v1/account/deletion/cancel": {},
      };
    });
    const session = JSON.stringify({ access: "a", refresh: "r", accessExpiresAt: 4e12 });
    const sessionStorage = { getItem: () => session, setItem() {} };
    Object.defineProperty(globalThis, "sessionStorage", { configurable: true, value: sessionStorage });

    const page = await twice(translate, createElement(load("account/AccountPanel"), { onSignedOut() {} }));
    await page.change(answer);
    for (now = 1; now < states.length; now++) {
      await page.press("Keep account");
      // First that the deletion is off, then the account as it is now.
      await page.change(answer);
      await page.change(answer);
    }
    assert.doesNotMatch(page.alone.textContent, /Keep account/);
  });
}

test("the footer says how the sync service is on a translated page", async (t) => {
  // The page asks once, however many of its parts want to know.
  const answer = server(t, () => ({ "/v1/info": { collections: ["tabs"] } }));
  const both = createElement("div", null, createElement(load("site/SyncStatus")));
  const [one, other] = [await twice(google, both), await twice(edge, both)];
  await one.change(answer);
  await other.change(() => {});
  assert.match(other.alone.textContent, /online/);
});
