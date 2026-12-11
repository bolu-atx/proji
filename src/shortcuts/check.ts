// The checks for an action list. They are plain functions: the gate test runs them on the app's
// list, and other tests prove that each rule rejects a bad list (docs/shortcuts.md, "Which action
// runs", rules 5 and 6). Every key rule runs once for each context of an action.

import { CONTEXTS, type Action, type Context } from "./action";
import { parseKey, typesText } from "./keystroke";

interface Entry {
  readonly action: Action;
  readonly context: Context;
  readonly key: string; // canonical text of the whole key
  readonly strokes: readonly string[];
}

/** Whether two keys cannot both run: the same key, or a single keystroke and a sequence that
 * starts with it. Two sequences with the same first keystroke do not collide: they share it. */
function collide(a: Entry, b: Entry): boolean {
  if (a.key === b.key) return true;
  return a.strokes.length !== b.strokes.length && a.strokes[0] === b.strokes[0];
}

/** Problems with the contexts of one action. */
function checkContexts(action: Action): string[] {
  const { contexts } = action;
  const problems: string[] = [];
  if (contexts.length === 0) problems.push(`"${action.id}" has no context`);
  if (new Set(contexts).size !== contexts.length) problems.push(`"${action.id}" lists a context twice`);
  for (const context of contexts) {
    if (!CONTEXTS.includes(context)) problems.push(`"${action.id}" has an unknown context "${context}"`);
  }
  if (contexts.length > 1 && (contexts.includes("global") || contexts.includes("dialog"))) {
    problems.push(`"${action.id}" is global or a dialog action and also in a pane: use one or the other`);
  }
  if (action.systemWide === true) {
    if (contexts.length !== 1 || contexts[0] !== "global") problems.push(`"${action.id}" is system-wide, so it must be global only`);
    if (action.keys.length > 1) problems.push(`"${action.id}" is system-wide, so it has at most one key`);
    for (const key of action.keys) {
      const parsed = parseKey(key);
      if (!("error" in parsed) && (parsed.strokes.length > 1 || typesText(parsed.strokes[0]))) {
        problems.push(`"${action.id}" is system-wide, so its key "${key}" must be one keystroke with mod, ctrl or alt`);
      }
    }
  }
  return problems;
}

/** Every problem in the list, as text. An empty list means that the list is fine. */
export function checkActions(actions: readonly Action[]): string[] {
  const problems: string[] = [];
  const entries: Entry[] = [];
  const ids = new Set<string>();

  for (const action of actions) {
    if (ids.has(action.id)) problems.push(`duplicate id "${action.id}"`);
    ids.add(action.id);
    problems.push(...checkContexts(action));
    for (const key of action.keys) {
      const parsed = parseKey(key);
      if ("error" in parsed) {
        problems.push(`"${action.id}" has an invalid key "${key}": ${parsed.error}`);
        continue;
      }
      for (const context of new Set(action.contexts)) {
        if (CONTEXTS.includes(context)) entries.push({ action, context, key: parsed.strokes.join(" "), strokes: parsed.strokes });
      }
    }
  }

  const inContext = (context: Context) => entries.filter((e) => e.context === context);

  // Rule 5: in one context, keys must not collide.
  for (const context of CONTEXTS) {
    const list = inContext(context);
    list.forEach((a, i) => {
      for (const b of list.slice(i + 1)) {
        if (!collide(a, b)) continue;
        const what = a.key === b.key ? "both use" : "collide:";
        problems.push(`in ${context}, "${a.action.id}" and "${b.action.id}" ${what} "${a.key}" and "${b.key}"`);
      }
    });
  }

  // Rule 6: a pane key replaces a global key only if the action says so. A dialog blocks the
  // global keys, so it needs no flag.
  const global = inContext("global").filter((e) => e.action.layerOnly !== true);
  for (const action of actions) {
    const own = entries.filter((e) => e.action === action && e.context !== "global" && e.context !== "dialog");
    const replaced = own.filter((e) => global.some((g) => collide(e, g)));
    if (replaced.length > 0 && action.replacesGlobal !== true) {
      const what = replaced.map((e) => `"${e.key}" in ${e.context}`).join(", ");
      problems.push(`"${action.id}" replaces a global key (${what}) without replacesGlobal`);
    }
    if (action.replacesGlobal === true && replaced.length === 0) {
      problems.push(`"${action.id}" says replacesGlobal, but it replaces no global key`);
    }
  }
  return problems;
}
