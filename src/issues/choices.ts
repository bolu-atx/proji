// What the list remembers in NSH `Storage`: the last view, the layout of each view, the closed
// parents and groups of each view, and (story 4.3) the sort and the filters of each view. Both
// layouts of a view share its sort and filters. Only IDs and choices are saved, never issue text
// and never a name: a filter saves the IDs that Rust gave (`status:new:To Do`, `user:<account ID>`,
// `label:<label>`, `version:<ID>`, `blocked:blocked`, `blocked:blocking`, `blocked:unknown`, `none`). Every value that is read is checked: a missing, old or
// bad value gives the default. The sizes are limited.
//
// Keys: `issues.view`, `issues.layout.<view>`, `issues.closed.<view>`, `issues.sort.<view>`,
// `issues.filters.<view>`, `issues.group.<view>` (story 7.5), and `issues.fields.<view>` (`fields/fields.ts`). The rows that a person closes while a filter is on are never saved.

import { Storage } from "nsh";

import type { FilterKind, Filters, GroupBy, Layout, SortKey } from "jira";

import { parseShown, type Shown } from "../fields/fields";

/** The most closed IDs kept for one view. The oldest go first. */
export const MAX_CLOSED = 2000;
/** The longest ID kept. A group ID can hold a label, and Jira allows 255 characters in one. */
const MAX_ID = 300;
/** The most views read at start. */
const MAX_VIEWS = 100;

const VIEW = "issues.view";
const LAYOUT = "issues.layout.";
const CLOSED = "issues.closed.";
const SORT = "issues.sort.";
const FILTERS = "issues.filters.";
const FIELDS = "issues.fields.";
const GROUP = "issues.group.";

/** The most chosen IDs kept for one filter type. */
export const MAX_FILTER_IDS = 50;
/** The longest filter text kept (a label can be long). */
const MAX_FILTER_ID = 200;
/** The most characters of a saved filter value that are read at all. */
const MAX_FILTER_TEXT = 8 * MAX_FILTER_IDS * (MAX_FILTER_ID + 3) + 100;

/** The saved choices. */
export interface Choices {
  view: string;
  layouts: Record<string, Layout>;
  closed: Record<string, string[]>;
  sorts: Record<string, Sort>;
  filters: Record<string, Filters>;
  fields: Record<string, Shown>;
  groups: Record<string, GroupBy>;
}

/** A sort: the key and the direction. */
export interface Sort {
  key: SortKey;
  reverse: boolean;
}

/** The sort of a view that has none saved: created, oldest first. */
export const DEFAULT_SORT: Sort = { key: "created", reverse: false };
/** No filter. */
export const NO_FILTERS: Filters = { statuses: [], assignees: [], labels: [], versions: [], blocked: [], epics: [], progress: [], levels: [] };
/** The field of `Filters` that holds the choices of each type. */
export const FILTER_FIELD: Record<FilterKind, keyof Filters> = { status: "statuses", assignee: "assignees", label: "labels", version: "versions", blocked: "blocked", epic: "epics", progress: "progress", level: "levels" };
/** The filters the list may use: a type that it does not offer (the timeline's epic, progress and level) never filters there, because it would hide issues with no chip to remove. */
export const forList = (filters: Filters): Filters => ({ ...filters, epics: [], progress: [], levels: [] });
/** The filters the timeline may use: label, epic, progress and level. */
export const forTimeline = (filters: Filters): Filters => ({ ...NO_FILTERS, labels: filters.labels, epics: filters.epics, progress: filters.progress, levels: filters.levels });
/** The filters the relation map may use: label and epic only. */
export const forMap = (filters: Filters): Filters => ({ ...NO_FILTERS, labels: filters.labels, epics: filters.epics });
const SORT_KEYS: readonly SortKey[] = ["created", "updated", "priority", "key", "due", "assignee"];
/** Every grouping of the grouped list, in the order of the menu. */
export const GROUPS: readonly GroupBy[] = ["status", "assignee", "reporter", "epic", "due", "label"];
/** The grouping of a view that has none saved. */
export const DEFAULT_GROUP: GroupBy = "status";

/** A saved grouping, or the default. */
export function parseGroup(value: unknown): GroupBy {
  return GROUPS.includes(value as GroupBy) ? (value as GroupBy) : DEFAULT_GROUP;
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

/** A saved sort, or the default. */
export function parseSort(value: unknown): Sort {
  if (typeof value !== "string" || value.length > 100) return DEFAULT_SORT;
  try {
    const data: unknown = JSON.parse(value);
    if (typeof data !== "object" || data === null) return DEFAULT_SORT;
    const { key, reverse } = data as { key?: unknown; reverse?: unknown };
    if (!SORT_KEYS.includes(key as SortKey)) return DEFAULT_SORT;
    return { key: key as SortKey, reverse: reverse === true };
  } catch {
    return DEFAULT_SORT;
  }
}

/** The text to save for a sort. */
export function sortText(sort: Sort): string {
  return JSON.stringify({ key: sort.key, reverse: sort.reverse });
}

/** The IDs of one filter type: text of a plain, short size, once each. Rust checks what they mean. */
function ids(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  const out: string[] = [];
  for (const id of value) {
    if (typeof id === "string" && id.length > 0 && id.length <= MAX_FILTER_ID && !out.includes(id)) out.push(id);
    if (out.length >= MAX_FILTER_IDS) break;
  }
  return out;
}

/** Saved filters: an object of eight lists of IDs (`epics`, `progress` and `levels` are used by the timeline only). Anything else is no filter. Bad entries are dropped. */
export function parseFilters(value: unknown): Filters {
  if (typeof value !== "string" || value.length > MAX_FILTER_TEXT) return NO_FILTERS;
  try {
    const data: unknown = JSON.parse(value);
    if (typeof data !== "object" || data === null || Array.isArray(data)) return NO_FILTERS;
    const record = data as Record<string, unknown>;
    return { statuses: ids(record["statuses"]), assignees: ids(record["assignees"]), labels: ids(record["labels"]), versions: ids(record["versions"]), blocked: ids(record["blocked"]), epics: ids(record["epics"]), progress: ids(record["progress"]), levels: ids(record["levels"]) };
  } catch {
    return NO_FILTERS;
  }
}

/** The text to save for filters. */
export function filtersText(filters: Filters): string {
  return JSON.stringify({ statuses: ids(filters.statuses), assignees: ids(filters.assignees), labels: ids(filters.labels), versions: ids(filters.versions), blocked: ids(filters.blocked), epics: ids(filters.epics), progress: ids(filters.progress), levels: ids(filters.levels) });
}

/** True if at least one value is chosen. */
export function hasFilters(filters: Filters): boolean {
  return filters.statuses.length + filters.assignees.length + filters.labels.length + filters.versions.length + filters.blocked.length + filters.epics.length + filters.progress.length + filters.levels.length > 0;
}

/** Reads the saved choices. A failed read gives the defaults. */
export async function loadChoices(): Promise<Choices> {
  const choices: Choices = { view: DEFAULT_VIEW, layouts: {}, closed: {}, sorts: {}, filters: {}, fields: {}, groups: {} };
  try {
    choices.view = parseView(await Storage.getItem(VIEW));
    const keys = (await Storage.keys()).slice(0, MAX_VIEWS * 8);
    for (const key of keys) {
      if (key.startsWith(LAYOUT)) {
        const view = parseView(key.slice(LAYOUT.length));
        if (view === key.slice(LAYOUT.length)) choices.layouts[view] = parseLayout(await Storage.getItem(key));
      } else if (key.startsWith(CLOSED)) {
        const view = parseView(key.slice(CLOSED.length));
        if (view === key.slice(CLOSED.length)) choices.closed[view] = parseClosed(await Storage.getItem(key));
      } else if (key.startsWith(SORT)) {
        const view = parseView(key.slice(SORT.length));
        if (view === key.slice(SORT.length)) choices.sorts[view] = parseSort(await Storage.getItem(key));
      } else if (key.startsWith(FILTERS)) {
        const view = parseView(key.slice(FILTERS.length));
        if (view === key.slice(FILTERS.length)) choices.filters[view] = parseFilters(await Storage.getItem(key));
      } else if (key.startsWith(GROUP)) {
        const view = parseView(key.slice(GROUP.length));
        if (view === key.slice(GROUP.length)) choices.groups[view] = parseGroup(await Storage.getItem(key));
      } else if (key.startsWith(FIELDS)) {
        const view = parseView(key.slice(FIELDS.length));
        if (view === key.slice(FIELDS.length)) choices.fields[view] = parseShown(await Storage.getItem(key), "issues");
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

/** Saves the grouping of one view. */
export function saveGroup(view: string, group: GroupBy) {
  save(GROUP + view, group);
}

/** Saves the closed IDs of one view. */
export function saveClosed(view: string, ids: readonly string[]) {
  save(CLOSED + view, closedText(ids));
}

/** Saves the sort of one view. */
export function saveSort(view: string, sort: Sort) {
  save(SORT + view, sortText(sort));
}

/** Saves the filters of one view. */
export function saveFilters(view: string, filters: Filters) {
  save(FILTERS + view, filtersText(filters));
}
