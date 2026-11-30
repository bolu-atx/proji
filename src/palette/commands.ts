// The rows of the command palette and of the shortcut help: plain functions of the action list, so
// a unit test reads them without a window. The action list is UI configuration, not issue data, so
// this shaping stays in TSX (docs/shortcuts.md, "One action list").

import type { CommandItem } from "nsh/base";

import type { Action, Context } from "../shortcuts/action";
import { keyDescription, keyLabels } from "../shortcuts/labels";
import { canRunNow } from "../shortcuts/plan";
import { PALETTE_ACTION_ID } from "./palette-actions";

/** Whether `action` belongs to `context`: it is one of that pane's actions, not a global one. */
function forContext(action: Action, context: Context): boolean {
  return context !== "global" && action.contexts.includes(context);
}

/** The groups in the order the screens show them: the ones that have an action of `context` first,
 * then the others, each in the order the list first has it. With the focus in the issues list, the
 * list's group comes before the global ones (story 4.4, "Decided", point 5). */
export function groupOrder(actions: readonly Action[], context: Context): string[] {
  const groups: string[] = [];
  for (const action of actions) if (!groups.includes(action.group)) groups.push(action.group);
  const first = groups.filter((group) => actions.some((action) => action.group === group && forContext(action, context)));
  return [...first, ...groups.filter((group) => !first.includes(group))];
}

/** The actions in the order the screens show them: group by group. `Command` shows a header for
 * adjacent items of one group, so the groups must be together. */
export function inGroupOrder(actions: readonly Action[], context: Context): Action[] {
  return groupOrder(actions, context).flatMap((group) => actions.filter((action) => action.group === group));
}

/** What the search matches for one key of the list: as shown (`⌘K`, `G I`) and as spoken (`G then
 * I`, `⌘K`). A key that the list check rejects is not searchable: the check reports it. */
export function keyKeywords(key: string): string[] {
  try {
    return [keyLabels(key).join(" "), keyDescription(key)];
  } catch {
    return [];
  }
}

/** The rows of the command palette: every action that is not for a dialog alone, in group order,
 * also the ones with no key. The palette's own action is left out (it is the palette), and an
 * action that cannot run from `origin` now is a row that cannot be chosen. */
export function paletteItems(actions: readonly Action[], origin: Context): CommandItem[] {
  const shown = actions.filter((action) => !action.contexts.includes("dialog") && action.layerOnly !== true && action.id !== PALETTE_ACTION_ID);
  return inGroupOrder(shown, origin).map((action) => ({
    id: action.id,
    label: action.label,
    group: action.group,
    keywords: [action.group],
    disabled: !canRunNow(action, origin, null),
  }));
}

/** The rows of the shortcut help: every action that has a shortcut, in group order. Nothing runs
 * from it, so no row is disabled. A dialog's actions are left out: they belong to another layer. */
export function helpItems(actions: readonly Action[], origin: Context): CommandItem[] {
  const shown = actions.filter((action) => !action.contexts.includes("dialog") && action.layerOnly !== true && action.keys.length > 0);
  return inGroupOrder(shown, origin).map((action) => ({
    id: action.id,
    label: action.label,
    group: action.group,
    keywords: [action.group, ...action.keys.flatMap(keyKeywords)],
    disabled: false,
  }));
}

/** The keys that a row shows: the palette shows the first one, the help every one of them. */
export function firstKey(action: Action): readonly string[] {
  return action.keys.slice(0, 1);
}

/** Every key of an action, as the help shows them. */
export function allKeys(action: Action): readonly string[] {
  return action.keys;
}
