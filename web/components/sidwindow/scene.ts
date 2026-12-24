// What an errand can do to the window on top of the pointers: mark a page, type into it, open and switch tabs, move
// the run on a step, stop at a permission card, and finish.

import type { Kit } from "./kit";
import { ERRANDS, type ErrandKey } from "./missions";
import { opening, type Flag, type PageKind, type Run, type ShowView } from "./view";

export type Update = (change: (view: ShowView) => ShowView) => void;

export type Scene = {
  k: Kit;
  set(page: PageKind, flags: Record<string, Flag>): void;
  /** Types into the mark `name` of `page`, one character at a time. */
  type(page: PageKind, name: string, text: string, pace?: number): Promise<void>;
  /** The agent opens `page` in a tab of its own (or brings it to the front), and waits for it to load. */
  open(page: PageKind): Promise<void>;
  /** The person types the request into the agent's composer and sends it. */
  ask(): Promise<void>;
  /** Step `i` starts: what the agent says of it, and what it is doing now. */
  step(i: number, said: string, now: string): void;
  now(text: string): void;
  /** The run stops at a permission card until it is answered. True: allowed. */
  permit(question: string, control: { answer?: (allow: boolean) => void }): Promise<boolean>;
  /** The run ends with `reply`; `done` steps were finished (all of them when left out). */
  finish(reply?: string, done?: number): void;
};

/** How long a permission card waits for the visitor before the stand-in pointer answers it. */
const PATIENCE = 7000;

export function makeScene(k: Kit, key: ErrandKey, update: Update, explicitApproval = false): Scene {
  const errand = ERRANDS[key];
  const flags = (page: PageKind, next: Record<string, Flag>) =>
    update((view) => {
      const all = { ...view.flags };
      for (const [name, value] of Object.entries(next)) all[`${page}:${name}`] = value;
      return { ...view, flags: all };
    });
  const run = (change: (run: Run) => Run) => update((view) => (view.run ? { ...view, run: change(view.run) } : view));
  let seq = 10;
  // The pages that have a tab already: a new one shows its spinner while it loads.
  const known = new Set<PageKind>(opening(key).tabs.map((tab) => tab.page));

  return {
    k,
    set: flags,
    async type(page, name, text, pace) {
      await k.type(text, (shown) => flags(page, { [name]: shown }), pace);
    },
    async open(page) {
      const fresh = !known.has(page);
      known.add(page);
      const id = `a${seq++}`;
      update((view) => {
        const found = view.tabs.find((tab) => tab.page === page);
        if (found) return { ...view, active: found.id };
        return { ...view, tabs: [...view.tabs, { id, page, byAgent: true, loading: true }], active: id };
      });
      await k.wait(60);
      if (fresh) {
        await k.wait(620);
        update((view) => ({ ...view, tabs: view.tabs.map((tab) => (tab.page === page ? { ...tab, loading: false } : tab)) }));
      }
      await k.wait(280);
    },
    async ask() {
      const field = await k.hot("composer");
      await k.you.to(field, { fx: 0.25, fy: 0.5 }, 700);
      await k.you.click();
      update((view) => ({ ...view, typing: true }));
      await k.wait(260);
      await k.type(errand.ask, (shown) => update((view) => ({ ...view, draft: shown })), 24);
      await k.wait(380);
      await k.you.to(await k.hot("send"), undefined, 420);
      await k.you.click();
      update((view) => ({
        ...view,
        draft: "",
        typing: false,
        sent: true,
        run: {
          stands: "working",
          steps: errand.steps.map((_, i) => (i === 0 ? "now" : "todo")),
          said: "",
          now: "Looking at the current tab",
          seconds: 0,
          cost: 0,
          open: false,
        },
      }));
      await k.wait(500);
      k.you.hide();
      await k.wait(500);
    },
    step(i, said, now) {
      run((r) => ({ ...r, steps: r.steps.map((_, j) => (j < i ? "done" : j === i ? "now" : "todo")), said, now }));
    },
    now: (text) => run((r) => ({ ...r, now: text })),
    async permit(question, control) {
      let answer: boolean | null = null;
      control.answer = (allow) => {
        answer = allow;
      };
      update((view) => (view.run ? { ...view, permission: explicitApproval ? "Send this invitation to Sarah and David?" : question, run: { ...view.run, stands: "leave", now: "" } } : view));
      if (explicitApproval) {
        while (answer === null) {
          if (k.fast) await new Promise<void>(resolve => setTimeout(resolve, 130));
          await k.wait(130);
        }
      } else {
        if (k.fast) answer = true;
        for (let waited = 0; waited < PATIENCE && answer === null; waited += 150) await k.wait(150);
        if (answer === null) {
          const allow = await k.hot("allow");
          await k.you.to(allow, undefined, 700);
          if (answer === null) {
            await k.you.click();
            // The visitor may have answered while the stand-in was pressing: theirs stands.
            answer ??= true;
          }
        }
      }
      control.answer = undefined;
      k.you.hide();
      update((view) => (view.run ? { ...view, permission: null, run: { ...view.run, stands: "working" } } : view));
      return answer ?? true;
    },
    finish(reply = errand.reply, done = errand.steps.length) {
      update((view) =>
        view.run
          ? {
              ...view,
              reply,
              permission: null,
              run: {
                ...view.run,
                stands: "done",
                steps: view.run.steps.map((_, j) => (j < done ? "done" : "todo")),
                said: "",
                now: "",
                seconds: k.fast ? errand.seconds : view.run.seconds,
                cost: k.fast ? errand.cost : view.run.cost,
              },
            }
          : view,
      );
    },
  };
}
