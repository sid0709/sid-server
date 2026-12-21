// What a chapter can do to the window, on top of the cursors: mark a page, open a tab, have the person ask, move the
// mission on a step, stop on a card for the person's OK. Each call changes the view the stage draws.

import type { Kit } from "./kit";
import { MISSIONS, type ChapterKey } from "./missions";
import type { Flag, PageKind, ShowView, StepState } from "./view";

export type Scene = {
  k: Kit;
  set(page: PageKind, flags: Record<string, Flag>): void;
  /** The agent opens `page` in a tab of its own, or brings its tab to the front. */
  open(page: PageKind): void;
  /** The person types the chapter's request into the agent's composer and sends it. */
  ask(): Promise<void>;
  /** Every step before `i` is done and step `i` runs. */
  step(i: number): void;
  /** Step `i` stops on its card until the person answers. */
  card(i: number): void;
  /** The person presses the card's OK button, and then rests their pointer unless `rest` is false. */
  approve(rest?: boolean): Promise<void>;
  done(): void;
  toast(text: string | null): void;
};

type Update = (change: (view: ShowView) => ShowView) => void;

export function makeScene(k: Kit, chapter: ChapterKey, update: Update): Scene {
  const mission = MISSIONS[chapter];
  let seq = 10;

  const progress = (i: number, at: StepState) =>
    update((view) => ({
      ...view,
      mission: {
        st: mission.steps.map((_, j) => (j < i ? "done" : j === i ? at : "todo")),
        state: at === "wait" ? "waiting" : i >= mission.steps.length ? "done" : "running",
      },
    }));

  return {
    k,
    set(page, flags) {
      update((view) => {
        const next = { ...view.flags };
        for (const [name, value] of Object.entries(flags)) next[`${page}:${name}`] = value;
        return { ...view, flags: next };
      });
    },
    open(page) {
      update((view) => {
        const found = view.tabs.find((tab) => tab.page === page);
        if (found) return { ...view, active: found.id };
        const id = `t${seq++}`;
        return { ...view, tabs: [...view.tabs, { id, page, byAgent: true }], active: id };
      });
    },
    async ask() {
      await k.park();
      await k.you.to(await k.hot("composer"), { fx: 0.3 }, 520);
      await k.you.click();
      await k.type(mission.ask, (shown) => update((view) => ({ ...view, draft: shown })));
      await k.wait(320);
      await k.you.to(await k.hot("send"), undefined, 300);
      await k.you.click();
      update((view) => ({
        ...view,
        draft: "",
        asked: true,
        mission: { st: mission.steps.map((_, j) => (j === 0 ? "run" : "todo")), state: "running" },
      }));
      await k.wait(520);
      await k.park();
    },
    step: (i) => progress(i, "run"),
    card: (i) => progress(i, "wait"),
    async approve(rest = true) {
      const ok = await k.hot("card-ok", 2500);
      await k.wait(460);
      await k.you.to(ok, undefined, 460);
      await k.wait(160);
      await k.you.click();
      if (rest) await k.park();
    },
    done: () => progress(mission.steps.length, "done"),
    toast: (text) => update((view) => ({ ...view, toast: text })),
  };
}
