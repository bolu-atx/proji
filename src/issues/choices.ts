// What the list remembers in NSH `Storage`: the last view, the layout of each view and the closed
// parents and groups of each view. Only IDs and choices are saved, never issue text. Every value
// that is read is checked: a missing, old or bad value gives the default. The sizes are limited.
//
// Keys: `issues.view`, `issues.layout.<view>`, `issues.closed.<view>`.

import { Storage } from "nsh";

import type { Layout } from "jira";

/** The most closed IDs kept for one view. The oldest go first. */
export const MAX_CLOSED = 2000;
/** The longest ID kept. */
const MAX_ID = 200;
/** The most views read at start. */
const MAX_VIEWS = 100;

const VIEW = "issues.view";
const LAYOUT = "issues.layout.";
const CLOSED = "issues.closed.";

/** The saved choices. */
export interface Choices {
  view: string;
  layouts: Record<string, Layout>;
  closed: Record<string, string[]>;
}

/** The view a person starts in when nothing is saved. */
export const DEFAULT_VIEW = "mine";
/** The tree is the default layout. */
export const DEFAULT_LAYOUT: Layout = "tree";

/** A view name that can be saved: `mine`, `all` or `project:<ID>`. Rust checks that the project
 * exists. Anything else is the default. */
export function parseView(value: unknown): string {
  if (typeof value !== "string") return DEFAULT_VIEW;
  return value === "mine" || value === "all" || /^project:[A-Za-z0-9_-]{1,40}$/.test(value) ? value : DEFAULT_VIEW;
}

/** A saved layout, or the default. */
export function parseLayout(value: unknown): Layout {
  return value === "tree" || value === "status" ? value : DEFAULT_LAYOUT;
}

/** Saved closed IDs: a JSON array of short text. Anything else is no closed ID. */
export function parseClosed(value: unknown): string[] {
  if (typeof value !== "string" || value.length > MAX_CLOSED * (MAX_ID + 3)) return [];
  try {
    const data: unknown = JSON.parse(value);
    if (!Array.isArray(data)) return [];
    const ids = data.filter((id): id is string => typeof id === "string" && id.length > 0 && id.length <= MAX_ID);
    return ids.slice(-MAX_CLOSED);
  } catch {
    return [];
  }
}

/** The text to save for closed IDs. */
export function closedText(ids: readonly string[]): string {
  return JSON.stringify(ids.slice(-MAX_CLOSED));
}

/** Reads the saved choices. A failed read gives the defaults. */
export async function loadChoices(): Promise<Choices> {
  const choices: Choices = { view: DEFAULT_VIEW, layouts: {}, closed: {} };
  try {
    choices.view = parseView(await Storage.getItem(VIEW));
    const keys = (await Storage.keys()).slice(0, MAX_VIEWS * 4);
    for (const key of keys) {
      if (key.startsWith(LAYOUT)) {
        const view = parseView(key.slice(LAYOUT.length));
        if (view === key.slice(LAYOUT.length)) choices.layouts[view] = parseLayout(await Storage.getItem(key));
      } else if (key.startsWith(CLOSED)) {
        const view = parseView(key.slice(CLOSED.length));
        if (view === key.slice(CLOSED.length)) choices.closed[view] = parseClosed(await Storage.getItem(key));
      }
    }
  } catch (error) {
    console.error(`proji: could not read the saved list choices, so the defaults apply: ${error}`);
  }
  return choices;
}

function save(key: string, value: string) {
  // The choice applies until the app closes even if saving fails.
  Storage.setItem(key, value).catch((error: unknown) => {
    console.error(`proji: could not save a list choice, so it will not survive a restart: ${error}`);
  });
}

/** Saves the last view. */
export function saveView(view: string) {
  save(VIEW, view);
}

/** Saves the layout of one view. */
export function saveLayout(view: string, layout: Layout) {
  save(LAYOUT + view, layout);
}

/** Saves the closed IDs of one view. */
export function saveClosed(view: string, ids: readonly string[]) {
  save(CLOSED + view, closedText(ids));
}
