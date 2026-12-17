// The stand-in for Rust's sort, filters and choices (story 4.3). Test support: the real rules are in
// Rust (`ext/jira/src/views/{sort,filter,choices}.rs`, with Rust tests). This follows them only as far as
// the TSX tests need: the four sorts with unknown values last, the four filters with OR inside a
// type and AND between types, and the choice lists with counts, search and a missing choice.
// All data and words are made up.

import type { ActiveFilter, Choice, ChoiceList, ChoicesQuery, FilterInfo, FilterKind, Filters, KindInfo, SortInfo, SortKey } from "jira";

import { FILTER_FIELD } from "./choices";
import { type Marks } from "./sample-blocks";
import type { Sample } from "./sample-data";

const KINDS: readonly FilterKind[] = ["status", "assignee", "label", "version", "blocked"];
const TITLES: Record<FilterKind, string> = { status: "Status", assignee: "Assignee", label: "Label", version: "Version", blocked: "Blocked", epic: "Epic", progress: "Progress", level: "Level" };
const FIELD = FILTER_FIELD;
/** The three choices of the Blocked type: ID, text, detail. They always show, and there is no "none". */
const BLOCKED_CHOICES = [
  { id: "blocked:blocked", text: "Blocked", detail: "Has an open blocker" },
  { id: "blocked:blocking", text: "Blocking", detail: "Blocks unfinished work" },
  { id: "blocked:unknown", text: "Unknown", detail: "Blocked state is not known" },
] as const;
/** The made-up site's priority order, highest first. */
const PRIORITIES = ["Highest", "High", "Medium", "Low"];
const NONE = "none";

/** The choice IDs that a sample has for a type. `null`: unknown. */
function values(sample: Sample, kind: FilterKind, marks: Marks): string[] | null {
  switch (kind) {
    case "blocked":
      return [marks.blocked !== null ? "blocked:blocked" : "", marks.blocking !== null ? "blocked:blocking" : "", marks.unknown !== null ? "blocked:unknown" : ""].filter((id) => id !== "");
    case "status":
      return [`status:${sample.category}:${sample.status}`];
    case "assignee":
      return sample.assignee === undefined ? [] : [`user:${sample.assignee.id}`];
    case "label":
      return (sample.labels ?? []).map((label) => `label:${label}`);
    case "version":
      return sample.versions === undefined ? null : sample.versions.map((version) => `version:${version.id}`);
    case "epic":
      return null; // the list has no epic type
    case "progress":
      return [sample.category === "done" ? "progress:done" : "progress:open"];
    case "level":
      return [`level:${sample.level ?? 0}`];
  }
}

/** True if the sample passes every type that has a choice. */
export function passes(sample: Sample, filters: Filters, marks: Marks): boolean {
  return KINDS.every((kind) => {
    const chosen = filters[FIELD[kind]];
    if (chosen.length === 0) return true;
    const have = values(sample, kind, marks);
    if (have === null) return false;
    return chosen.some((id) => (id === NONE ? kind !== "blocked" && have.length === 0 : have.includes(id)));
  });
}

export const isFiltering = (filters: Filters) => KINDS.some((kind) => filters[FIELD[kind]].length > 0);

const number = (key: string) => Number(key.slice(key.lastIndexOf("-") + 1));

/** The comparator of a sort: unknown last in both directions, ties by ID as a number. */
export function comparator(key: SortKey, reverse: boolean) {
  const known = (s: Sample) => (key === "priority" ? s.priority !== undefined : key === "due" ? s.due !== undefined : key === "assignee" ? s.assignee !== undefined : true);
  const within = (a: Sample, b: Sample) => {
    switch (key) {
      case "created":
      case "updated":
        return a.day - b.day;
      case "key":
        return a.key.slice(0, a.key.lastIndexOf("-")).localeCompare(b.key.slice(0, b.key.lastIndexOf("-"))) || number(a.key) - number(b.key);
      case "priority":
        return PRIORITIES.indexOf(a.priority ?? "") - PRIORITIES.indexOf(b.priority ?? "");
      case "due":
        return (a.due ?? "").localeCompare(b.due ?? "");
      case "assignee":
        return (a.assignee?.name ?? "").localeCompare(b.assignee?.name ?? "");
    }
  };
  return (a: Sample, b: Sample) => Number(!known(a)) - Number(!known(b)) || (reverse ? -1 : 1) * within(a, b) || Number(a.id) - Number(b.id);
}

const DIRECTION: Record<SortKey, [string, string]> = {
  created: ["oldest first", "newest first"],
  updated: ["oldest first", "newest first"],
  priority: ["highest first", "lowest first"],
  key: ["lowest first", "highest first"],
  due: ["earliest first", "latest first"],
  assignee: ["A to Z", "Z to A"],
};
const NAMES: Record<SortKey, string> = { created: "Created", updated: "Updated", priority: "Priority", key: "Key", due: "Due date", assignee: "Assignee" };

export function sortInfo(key: SortKey, reverse: boolean): SortInfo {
  const text = `${NAMES[key]}, ${DIRECTION[key][reverse ? 1 : 0]}`;
  return {
    key,
    reverse,
    text,
    name: `Sort. Now: ${text}`,
    options: (["updated", "created", "priority", "key", "due", "assignee"] as const).map((option) => ({ key: option, text: NAMES[option] })),
  };
}

interface Entry {
  id: string;
  text: string;
  detail: string | null;
  count: number;
  none: boolean;
}

function entries(samples: readonly Sample[], kind: FilterKind, marks: Map<string, Marks>): Entry[] {
  const table = new Map<string, Entry>();
  const bump = (id: string, text: string, detail: string | null, none = false) => {
    const entry = table.get(id) ?? { id, text, detail, count: 0, none };
    entry.count++;
    table.set(id, entry);
  };
  for (const s of samples) {
    if (kind === "blocked") for (const id of values(s, kind, marks.get(s.id) ?? { blocked: null, unknown: null, blocking: null }) ?? []) bump(id, BLOCKED_CHOICES.find((c) => c.id === id)!.text, BLOCKED_CHOICES.find((c) => c.id === id)!.detail);
    if (kind === "status") bump(`status:${s.category}:${s.status}`, s.status, s.category === "new" ? "To do" : s.category === "done" ? "Done" : "In progress");
    if (kind === "assignee") (s.assignee === undefined ? bump(NONE, "Unassigned", null, true) : bump(`user:${s.assignee.id}`, s.assignee.name, null));
    if (kind === "label") {
      if ((s.labels ?? []).length === 0) bump(NONE, "No label", null, true);
      for (const label of new Set(s.labels ?? [])) bump(`label:${label}`, label, null);
    }
    if (kind === "version" && s.versions !== undefined) {
      if (s.versions.length === 0) bump(NONE, "No version", null, true);
      for (const v of s.versions) bump(`version:${v.id}`, v.name, s.project === "1" ? "APP" : "OPS");
    }
  }
  if (kind === "blocked") {
    for (const c of BLOCKED_CHOICES) if (!table.has(c.id)) table.set(c.id, { id: c.id, text: c.text, detail: c.detail, count: 0, none: false });
    return BLOCKED_CHOICES.map((c) => table.get(c.id)!);
  }
  if ((kind === "assignee" || kind === "label" || kind === "version") && !table.has(NONE)) table.set(NONE, { id: NONE, text: { assignee: "Unassigned", label: "No label", version: "No version" }[kind], detail: null, count: 0, none: true });
  return [...table.values()].sort((a, b) => Number(b.none) - Number(a.none) || a.text.toLowerCase().localeCompare(b.text.toLowerCase()) || a.id.localeCompare(b.id));
}

const issues = (n: number) => (n === 1 ? "1 issue" : `${n} issues`);

/** The words for a value that no issue has any more. */
const missingText = (kind: FilterKind, id: string) => (kind === "assignee" ? "Unknown person" : kind === "version" ? "Unknown version" : kind === "blocked" || kind === "progress" ? "Unknown choice" : kind === "level" ? "Unknown level" : kind === "status" ? id.split(":").slice(2).join(":") : id.replace(/^label:/, ""));

/** `ChoicesQuery` answered from the samples of the view. */
export function choiceList(samples: readonly Sample[], query: ChoicesQuery, revision: number, marks: Map<string, Marks>): ChoiceList {
  const needle = query.text.trim().toLowerCase();
  const found = entries(samples, query.kind, marks);
  const hit = (text: string, detail: string | null) => needle === "" || text.toLowerCase().includes(needle) || (detail ?? "").toLowerCase().includes(needle);
  const choices: Choice[] = found
    .filter((e) => hit(e.text, e.detail))
    .map((e) => ({
      id: e.id,
      text: e.text,
      detail: e.detail,
      count: e.count,
      countText: issues(e.count),
      none: e.none,
      selected: query.selected.includes(e.id),
      missing: false,
      name: `${e.text}${e.detail === null ? "" : ` (${e.detail})`}, ${issues(e.count)}`,
    }));
  for (const id of new Set(query.selected)) {
    if (found.some((e) => e.id === id)) continue;
    const text = missingText(query.kind, id);
    if (hit(text, null)) choices.push({ id, text, detail: "no longer available", count: 0, countText: "no longer available", none: false, selected: true, missing: true, name: `${text}, no longer available` });
  }
  const cut = choices.length > 300;
  return {
    revision,
    kind: query.kind,
    title: TITLES[query.kind],
    placeholder: `Search ${TITLES[query.kind].toLowerCase()}`,
    choices: choices.filter((c, at) => at < 300 || c.selected),
    total: choices.length,
    cutText: cut ? `Showing 300 of ${choices.length}. Type to narrow the list.` : null,
    emptyText: needle === "" ? "No values in this view." : "No value matches the search.",
  };
}

/** The chips and the types of a read. */
export function filterInfo(samples: readonly Sample[], filters: Filters, marks: Map<string, Marks>): FilterInfo {
  const chips: ActiveFilter[] = [];
  for (const kind of KINDS) {
    const found = entries(samples, kind, marks);
    for (const id of filters[FIELD[kind]]) {
      const entry = found.find((e) => e.id === id);
      const words = entry === undefined ? `${missingText(kind, id)} (no longer available)` : kind === "version" && entry.detail !== null ? `${entry.text} (${entry.detail})` : entry.text;
      const text = `${TITLES[kind]}: ${words}`;
      chips.push({ kind, id, text, missing: entry === undefined, name: `Remove filter ${text}` });
    }
  }
  const kinds: KindInfo[] = KINDS.map((kind) => {
    const chosen = chips.filter((chip) => chip.kind === kind).length;
    const chosenText = chosen === 0 ? "" : `${chosen} chosen`;
    return { kind, title: TITLES[kind], chosen, chosenText, name: chosen === 0 ? TITLES[kind] : `${TITLES[kind]}, ${chosenText}` };
  });
  return { active: isFiltering(filters), chips, kinds, clearText: "Clear filters" };
}
