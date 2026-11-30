// What the find tests share: the real app with a stand-in session (`openList`), opening the window, typing, and
// reading the rows that screen readers hear. NONE OF THE TESTS THAT USE IT HAS BEEN RUN.

import type { AccessibilityNode } from "nsh/test";

import { createStandInClient, type StandInClient } from "../issues/bridge-client";
import { openList, type ListApp } from "../issues/test-driver";

export { hold, openList, selected, shownIds, type ListApp } from "../issues/test-driver";

/** The search field of the find window (its `searchAccessibilityLabel`). */
export const FIELD = "label:Find an issue";

/** Opens the window with Cmd+F and waits for its search field. */
export async function openFind(app: ListApp) {
  await app.keyboard.press("mod+f");
  await app.waitFor("id:find-command");
  await app.waitFor(FIELD);
}

/** Types into the field (it replaces the text). */
export async function typeFind(app: ListApp, text: string) {
  await app.clear(FIELD);
  if (text !== "") await app.type(FIELD, text);
}

/** The rows that screen readers hear in the window, from the top of the screen down: a row's name is Rust's `name`. The accessibility tree is
 * NOT in visual order after the list changes (rows keep their tree place and move on screen), so the order is that of `layout(...).y`. */
export function findRows(app: ListApp): { name: string; selected: boolean; disabled: boolean }[] {
  const found: { name: string; selected: boolean; disabled: boolean }[] = [];
  const walk = (node: AccessibilityNode) => {
    // `Command` never sets `selected` (nsh-base command.rs: the highlight is only projected as `focus:`), so the highlighted row is the one
    // that `itemClass` paints (`focus:bg-accent`, src/palette/command-dialog.tsx): it is the only row with a background color.
    if (node.role === "option") found.push({ name: node.name, selected: app.viewStyle(`label:${node.name}`)?.backgroundColor !== undefined, disabled: node.disabled });
    for (const child of node.children) walk(child);
  };
  const root = app.accessibility("id:find-command");
  if (root !== null) walk(root);
  const top = new Map(found.map((row) => [row, app.layout(`label:${row.name}`)?.y ?? Number.MAX_SAFE_INTEGER]));
  return found.sort((a, b) => top.get(a)! - top.get(b)!); // a stable sort: rows with no place keep their tree order
}

export const rowNames = (app: ListApp) => findRows(app).map((row) => row.name);
export const highlightedName = (app: ListApp) => findRows(app).find((row) => row.selected)?.name ?? null;

/** Opens the app in All Issues, tree layout, with a stand-in that lives in the app (the bridge): the test's one, or a new one. */
export const inAll = (options: Omit<Parameters<typeof openList>[0] & object, "stand"> & { stand?: StandInClient } = {}) =>
  openList({ ...options, stand: options.stand ?? createStandInClient(), storage: { "issues.view": "all", "issues.layout.all": "tree", ...options.storage } });

/** Holds every `find` from now on. The test answers each one by its text, newest first if it asks for one text twice. Typing asks once for each letter. */
export async function holdFinds(stand: StandInClient) {
  await stand.script("find", { kind: "hold" });
  const base = stand.find.calls.finds.length;
  const waiting: number[] = []; // the call numbers still held, in order
  let seen = 0;
  let stopped = false;
  const sync = () => {
    while (!stopped && base + seen < stand.find.calls.finds.length) waiting.push(base + seen++);
  };
  const at = (text: string) => {
    sync();
    const index = waiting.map((call) => stand.find.calls.finds[call]).lastIndexOf(text);
    if (index < 0) throw new Error(`No held find for "${text}".`);
    waiting.splice(index, 1);
    return index;
  };
  return {
    /** Ends the hold: later finds are answered at once, and the ones that wait stay held. */
    async stop() {
      sync();
      stopped = true;
      await stand.script("find", null);
    },
    /** The texts that wait for an answer. */
    texts: () => (sync(), waiting.map((call) => stand.find.calls.finds[call]!)),
    /** Answers the newest held find for `text` as the stand-in does without a hold. */
    answer: (text: string) => stand.release("find", undefined, at(text)),
    /** Rejects it. */
    fail: (text: string, message = "The saved issues cannot be read now.") => stand.fail("find", message, at(text)),
    /** Answers every one that waits. */
    async answerAll() {
      sync();
      while (waiting.length > 0) {
        waiting.shift();
        await stand.release("find", undefined, 0);
      }
    },
  };
}
