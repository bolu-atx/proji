// Made-up issues for tests and screenshots, and a stand-in for Rust's read that turns them into
// rows. It is test support: the real rules are in Rust (`ext/jira/src/views/`, with Rust tests and
// end-to-end tests). This stand-in follows them only as far as the TSX tests need. All names are
// made up.

import type { GroupBy, ChoiceList, ChoicesQuery, Layout, PullMark, SidebarItem, SyncStatus, ViewQuery, ViewRead, ViewRow } from "jira";

import { NO_FILTERS } from "./choices";
import { belowMarker, marksFor, marksOf, type Marks } from "./sample-blocks";
import { choiceList, comparator, filterInfo, isFiltering, passes, sortInfo } from "./sample-filter";

/** One made-up issue. `day` is the creation day in November 2026 (an older day sorts first). */
export interface Sample {
  id: string;
  key: string;
  title: string;
  /** The pull request marker as Rust writes it (story 6.11). Left out: none. */
  pulls?: PullMark;
  status: string;
  category: "new" | "indeterminate" | "done";
  project: "1" | "2";
  day: number;
  parent?: string;
  mine?: boolean;
  context?: boolean;
  /** The parent is not available. */
  orphan?: boolean;
  labels?: string[];
  /** The priority, one of Highest, High, Medium, Low. Left out: none. */
  priority?: "Highest" | "High" | "Medium" | "Low";
  /** The fix versions. Left out: unknown. `[]`: none. */
  versions?: { id: string; name: string }[];
  /** The assignee. Left out: nobody. */
  assignee?: { id: string; name: string };
  /** The start day, `YYYY-MM-DD` (the timeline). Left out: none. */
  start?: string;
  /** The due day, `YYYY-MM-DD`. Left out: none. */
  due?: string;
  /** The issue type's level: 1 is an epic. Left out: 0. */
  level?: number;
  /** The IDs of the issues that block this one. An ID that is not a sample is a blocker that is not saved: its state is not known. */
  blockedBy?: string[];
  /** Other links, from this issue's side: Jira's name for the direction and the other issue's ID (an ID that is not a sample is not saved). */
  related?: { name: string; id: string }[];
}

/** A query for tests: the view and layout, no sort change, no filter. */
export function listQuery(view: string, layout: Layout, extra: Partial<ViewQuery> = {}): ViewQuery {
  return { view, layout, group: "status", closed: [], sort: "created", reverse: false, filters: NO_FILTERS, filterClosed: [], ...extra };
}

const long = "Make the nightly export of archived project reports retry after a rate limit, keep the partial file and tell the person which rows were skipped";

/** A varied project: epics, stories and subtasks, a deep chain, long titles, a context parent, an
 * unavailable parent, statuses with the same name in two categories. */
const BASE: readonly Sample[] = [
  { id: "100", key: "APP-100", title: "Faster sync", status: "In Progress", category: "indeterminate", project: "1", day: 2, mine: true, pulls: { tone: "open", label: "", tip: "1 pull request, open" } },
  { id: "120", key: "APP-120", title: "Store issues by ID", status: "Done", category: "done", project: "1", day: 3, parent: "100", mine: true, labels: ["data"], blockedBy: ["31"] },
  { id: "142", key: "APP-142", title: "Keep the selected issue", status: "In Progress", category: "indeterminate", project: "1", day: 4, parent: "100", mine: true, labels: ["sync"], priority: "High", versions: [{ id: "7", name: "1.0" }], assignee: { id: "u1", name: "Ada Lovelace" }, pulls: { tone: "merged", label: "2", tip: "2 pull requests, merged" } },
  { id: "143", key: "APP-143", title: "Save the selected ID", status: "Done", category: "done", project: "1", day: 5, parent: "142", mine: true, priority: "Highest", versions: [{ id: "7", name: "1.0" }], assignee: { id: "u1", name: "Ada Lovelace" } },
  { id: "144", key: "APP-144", title: "Test with reordered rows", status: "To Do", category: "new", project: "1", day: 6, parent: "142", mine: true, priority: "Low", versions: [] },
  { id: "151", key: "APP-151", title: "Retry after a rate limit", status: "To Do", category: "new", project: "1", day: 7, parent: "100", labels: ["sync"], blockedBy: ["144"], related: [{ name: "relates to", id: "133" }, { name: "is duplicated by", id: "800" }] },
  { id: "110", key: "APP-110", title: "New navigation", status: "In Review", category: "indeterminate", project: "1", day: 8 },
  { id: "112", key: "APP-112", title: "Switch views from the rail", status: "In Review", category: "indeterminate", project: "1", day: 9, parent: "110", mine: true, labels: ["ui"] },
  { id: "115", key: "APP-115", title: "Show hints for each view", status: "To Do", category: "new", project: "1", day: 10, parent: "110", labels: ["ui"], blockedBy: ["999"] },
  { id: "133", key: "APP-133", title: "Show sync errors", status: "To Do", category: "new", project: "1", day: 11, mine: true, labels: ["ui", "sync"], blockedBy: ["120"] },
  { id: "160", key: "APP-160", title: "Fix a typo in settings", status: "To Do", category: "new", project: "1", day: 12, labels: ["ui"], priority: "Medium", versions: [{ id: "8", name: "1.1" }], assignee: { id: "u2", name: "Bo Chen" }, blockedBy: ["31", "151"] },
  { id: "170", key: "APP-170", title: long, status: "In Progress", category: "indeterminate", project: "1", day: 13, mine: true, labels: ["export", "reports"] },
  { id: "171", key: "APP-171", title: "Write the retry loop", status: "To Do", category: "new", project: "1", day: 14, parent: "170" },
  { id: "172", key: "APP-172", title: "Keep the partial file", status: "To Do", category: "new", project: "1", day: 15, parent: "171" },
  { id: "173", key: "APP-173", title: "Name the skipped rows", status: "To Do", category: "new", project: "1", day: 16, parent: "172" },
  { id: "174", key: "APP-174", title: "Show the skipped rows in a list", status: "To Do", category: "new", project: "1", day: 17, parent: "173" },
  { id: "175", key: "APP-175", title: "Add a button for the list", status: "To Do", category: "new", project: "1", day: 18, parent: "174" },
  { id: "176", key: "APP-176", title: "Check the list with a screen reader", status: "To Do", category: "new", project: "1", day: 19, parent: "175" },
  { id: "30", key: "OPS-30", title: "Renew certificates", status: "In Progress", category: "indeterminate", project: "2", day: 3, labels: ["ops"] },
  { id: "31", key: "OPS-31", title: "Rotate the staging keys", status: "To Do", category: "new", project: "2", day: 4, parent: "30", mine: true },
  { id: "32", key: "OPS-32", title: "Update the runbook", status: "Done", category: "done", project: "2", day: 5, parent: "30" },
  { id: "40", key: "OPS-40", title: "Review the backup plan", status: "In Review", category: "new", project: "2", day: 6, labels: ["ops"], priority: "High", versions: [{ id: "70", name: "1.0" }] },
  { id: "41", key: "OPS-41", title: "Archive last year's tickets", status: "Done", category: "done", project: "2", day: 7, mine: true },
  { id: "50", key: "OPS-50", title: "Move the report job to the new queue", status: "To Do", category: "new", project: "2", day: 8, parent: "900", orphan: true },
  { id: "900", key: "OPS-900", title: "Platform migration", status: "In Progress", category: "indeterminate", project: "2", day: 30, context: true },
  { id: "60", key: "APP-60", title: "Child of a parent in another project", status: "To Do", category: "new", project: "1", day: 20, parent: "900", mine: true },
];

/** The dates and links of the made-up timeline (today is 2026-11-29 in the stand-in). Varied on purpose: a bar, a
 * diamond (due only), a start marker, a start after its due day, a done issue, a late issue, parents with no dates.
 * The links are `blockedBy` (APP-144 blocks APP-151 and conflicts with it; OPS-31 is in another project; APP-999 is not
 * saved; APP-133 has no dates). */
const TIMELINE: Record<string, Pick<Sample, "start" | "due" | "level">> = {
  "100": { level: 1 },
  "110": { start: "2026-11-09", due: "2027-01-15", level: 1 },
  "120": { start: "2026-11-02", due: "2026-11-13" },
  "142": { start: "2026-11-16", due: "2026-12-11" },
  "143": { due: "2026-11-20" },
  "144": { start: "2026-12-02", due: "2026-12-09" },
  "151": { start: "2026-12-07", due: "2026-12-23" },
  "112": { start: "2026-11-09", due: "2026-11-27" },
  "115": { start: "2026-12-07" },
  "160": { start: "2026-12-10", due: "2026-12-03" },
  "170": { start: "2026-11-23", due: "2026-12-30" },
  "171": { start: "2026-11-23", due: "2026-12-02" },
  "172": { start: "2026-12-03", due: "2026-12-09" },
  "173": { start: "2026-12-10", due: "2026-12-14" },
  "174": { start: "2026-12-15", due: "2026-12-18" },
  "175": { start: "2026-12-21", due: "2026-12-23" },
  "176": { start: "2026-12-28", due: "2026-12-30" },
  "30": { start: "2026-11-16", due: "2026-12-04", level: 1 },
  "31": { start: "2026-11-30", due: "2026-12-04" },
  "32": { start: "2026-11-16", due: "2026-11-27" },
  "40": { due: "2026-11-25" },
  "41": { start: "2026-10-26", due: "2026-11-06" },
  "60": { start: "2026-12-14", due: "2027-01-08" },
};

/** The made-up issues, with the timeline's dates. */
export const SAMPLES: readonly Sample[] = BASE.map((sample) => ({ ...sample, ...TIMELINE[sample.id] }));

const MONTH = "Nov";
const dateText = (day: number) => `${MONTH} ${day}`;
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/** `2026-12-09` as `Dec 9`, with its year if that is not 2026, as Rust writes a day. */
const dayText = (day: string) => `${MONTHS[Number(day.slice(5, 7)) - 1]} ${Number(day.slice(8))}${day.startsWith("2026") ? "" : `, ${day.slice(0, 4)}`}`;
const kindOf = (category: string) => (category === "new" ? "todo" : category === "indeterminate" ? "progress" : category === "done" ? "done" : "unknown");
const inView = (sample: Sample, view: string) =>
  !sample.context && (view === "mine" ? sample.mine === true : view === "all" ? true : view === `project:${sample.project}`);
/** The issues that show: the view's, and among them the ones that pass the filters. */
const shown = (sample: Sample, query: ViewQuery, marks: Map<string, Marks>) => inView(sample, query.view) && passes(sample, query.filters, marksOf(marks, sample));
/** The closed rows that count: while a filter is on, only the ones closed during it. */
const closedOf = (query: ViewQuery) => new Set(isFiltering(query.filters) ? query.filterClosed : query.closed);

function base(sample: Sample, row: Partial<ViewRow>, marks: Map<string, Marks>): ViewRow {
  const mark = marksOf(marks, sample);
  const spoken = [mark.blocked, mark.unknown, mark.blocking, row.belowBlocked ?? null].map((m) => (m === null ? "" : ` ${m.tip}.`)).join("");
  return {
    id: sample.id,
    issueId: sample.id,
    icon: true,
    kind: "issue",
    level: 1,
    indent: 0,
    canOpen: false,
    open: false,
    key: sample.key,
    title: sample.title,
    statusKind: kindOf(sample.category),
    statusName: sample.status,
    labels: (sample.labels ?? []).slice(0, 2),
    labelsNote: "",
    assigneeText: sample.assignee?.name ?? "Unassigned",
    assigneeSpoken: sample.assignee === undefined ? "Unassigned." : `Assignee: ${sample.assignee.name}.`,
    dueColumn: sample.due === undefined ? "" : `Due ${dayText(sample.due)}`,
    dueSpoken: sample.due === undefined ? "No due date." : `Due ${dayText(sample.due)}.`,
    labelsText: (sample.labels ?? []).join(", "),
    dateText: dateText(sample.day),
    updatedText: dateText(sample.day),
    dueText: "",
    parentKey: "",
    dimmed: false,
    blocked: mark.blocked,
    blockedUnknown: mark.unknown,
    blocking: mark.blocking,
    pulls: sample.pulls ?? null,
    name: `${sample.key}, ${sample.title}. Status: ${sample.status}.${spoken}`,
    ...row,
  };
}

function treeRows(samples: readonly Sample[], query: ViewQuery, marks: Map<string, Marks>): { rows: ViewRow[]; closeable: string[] } {
  const closed = closedOf(query);
  const byAge = comparator(query.sort, query.reverse);
  const byId = new Map(samples.map((s) => [s.id, s]));
  const parentOf = (s: Sample) => (s.orphan || s.parent === undefined ? undefined : byId.get(s.parent));
  const visible = new Set(samples.filter((s) => shown(s, query, marks)).map((s) => s.id));
  for (const id of [...visible]) for (let p = parentOf(byId.get(id)!); p !== undefined && !visible.has(p.id); p = parentOf(p)) visible.add(p.id);
  const kids = new Map<string, Sample[]>();
  const roots: Sample[] = [];
  for (const s of samples.filter((x) => visible.has(x.id))) {
    const parent = parentOf(s);
    if (parent === undefined) roots.push(s);
    else kids.set(parent.id, [...(kids.get(parent.id) ?? []), s]);
  }
  const rows: ViewRow[] = [];
  const walk = (s: Sample, level: number, parentRow: string | null) => {
    const children = (kids.get(s.id) ?? []).sort(byAge);
    const mine = children.filter((c) => shown(c, query, marks));
    const done = mine.filter((c) => c.category === "done").length;
    const open = !closed.has(s.id);
    // Below a closed parent: the issues in the view that are blocked or unknown (a done issue has no marker).
    const below = (p: Sample): [number, number] =>
      (kids.get(p.id) ?? []).reduce<[number, number]>(
        ([b, u], c) => {
          const m = shown(c, query, marks) ? marksOf(marks, c) : null;
          const [cb, cu] = below(c);
          return [b + cb + (m?.blocked != null ? 1 : 0), u + cu + (m?.unknown != null ? 1 : 0)];
        },
        [0, 0],
      );
    const [belowBlocked, belowUnknown] = children.length > 0 && !open ? below(s) : [0, 0];
    rows.push(
      base(s, {
        level,
        indent: Math.min(level - 1, 4) * 20,
        levelText: level > 5 ? `L${level}` : null,
        canOpen: children.length > 0,
        open: children.length > 0 && open,
        parentRow,
        firstChild: children.length > 0 && open ? children[0]!.id : null,
        parentKey: parentOf(s)?.key ?? "",
        countText: mine.length > 0 ? `${done}/${mine.length}` : null,
        countTip: mine.length > 0 ? "Counts only the child issues that are saved." : null,
        dimmed: !shown(s, query, marks),
        warning: s.orphan ? "Parent not available" : null,
        belowBlocked: belowMarker(belowBlocked, belowUnknown),
      }, marks),
    );
    if (open) children.forEach((c) => walk(c, level + 1, s.id));
  };
  roots.sort(byAge).forEach((s) => walk(s, 1, null));
  const closeable = samples.filter((s) => (kids.get(s.id) ?? []).length > 0).map((s) => s.id);
  return { rows, closeable };
}

function statusRows(samples: readonly Sample[], query: ViewQuery, marks: Map<string, Marks>): { rows: ViewRow[]; closeable: string[] } {
  const closed = closedOf(query);
  const byAge = comparator(query.sort, query.reverse);
  const rank = { new: 0, indeterminate: 1, done: 2 } as const;
  // Rust has every grouping (`views/groups.rs`). Here: by status, or by label, where an issue has a row under each label.
  const byLabel = query.group === "label";
  const groups = new Map<string, Sample[]>();
  for (const s of samples.filter((x) => shown(x, query, marks)).sort(byAge)) {
    const ids = !byLabel ? [`status:${s.category}:${s.status}`] : (s.labels ?? []).length === 0 ? ["group:label:none"] : s.labels!.map((label) => `group:label:name:${label}`);
    for (const id of ids) groups.set(id, [...(groups.get(id) ?? []), s]);
  }
  const titleOf = (id: string, first: Sample) => (!byLabel ? first.status : id === "group:label:none" ? "No label" : id.slice("group:label:name:".length));
  const ordered = [...groups.entries()].sort(([x, a], [y, b]) =>
    byLabel
      ? Number(x === "group:label:none") - Number(y === "group:label:none") || x.localeCompare(y)
      : rank[a[0]!.category] - rank[b[0]!.category] || a[0]!.status.localeCompare(b[0]!.status));
  const rowId = (group: string, s: Sample) => (byLabel ? `label-row:${s.id}:${group}` : s.id);
  const rows: ViewRow[] = [];
  const byId = new Map(samples.map((s) => [s.id, s]));
  for (const [id, members] of ordered) {
    const first = members[0]!;
    const open = !closed.has(id);
    const title = titleOf(id, first);
    rows.push({
      ...base(first, { id, issueId: "", icon: !byLabel, kind: "group", canOpen: true, open, key: "", title, dateText: "", updatedText: "", labels: [], labelsText: "", assigneeText: "", assigneeSpoken: "", dueColumn: "", dueSpoken: "", blocked: null, blockedUnknown: null, blocking: null }, marks),
      firstChild: open ? rowId(id, first) : null,
      countText: String(members.length),
      name: `${title}, ${members.length} issues, ${open ? "expanded" : "collapsed"}`,
    });
    if (open) {
      for (const s of members) {
        const parent = s.parent === undefined ? undefined : byId.get(s.parent);
        rows.push(base(s, { id: rowId(id, s), parentRow: id, listParent: parent?.key ?? null, parentKey: parent?.key ?? "" }, marks));
      }
    }
  }
  return { rows, closeable: ordered.map(([id]) => id) };
}

const GROUP_NAMES: Record<GroupBy, string> = { status: "Status", assignee: "Assignee", reporter: "Reporter", epic: "Epic", due: "Due date", label: "Label" };
/** Rust's words about the grouping (`views/groups.rs`). */
const groupInfo = (by: GroupBy): ViewRead["group"] => ({ by, text: `Grouped by ${GROUP_NAMES[by].toLowerCase()}`, options: (Object.keys(GROUP_NAMES) as GroupBy[]).map((option) => ({ by: option, text: GROUP_NAMES[option] })) });

/** What `Session.readView` answers, made from the samples. `samples` is the saved data. */
export function sampleRead(query: ViewQuery, samples: readonly Sample[] = SAMPLES, revision = 1): ViewRead {
  const known = query.view === "mine" || query.view === "all" || query.view === "project:1" || query.view === "project:2";
  const view = known ? query.view : "mine";
  const asked = { ...query, view };
  const filtered = isFiltering(query.filters);
  const members = samples.filter((s) => inView(s, view));
  const marks = marksFor(samples);
  const { rows, closeable } = (query.layout === "tree" ? treeRows : statusRows)(samples, asked, marks);
  const count = (v: string) => samples.filter((s) => inView(s, v)).length;
  const item = (v: string, title: string): SidebarItem => ({ view: v, title, countText: String(count(v)), name: `${title}, ${count(v)} issues` });
  const selected = query.selected ?? null;
  // Like Rust's `views/select.rs`: the selected row, else a row of the same issue.
  const found = selected === null ? undefined : (rows.find((r) => r.id === selected) ?? rows.find((r) => r.issueId === (selected.startsWith("label-row:") ? selected.split(":")[1] : selected)));
  return {
    revision,
    view,
    layout: query.layout,
    title: view === "mine" ? "My Issues" : view === "all" ? "All Issues" : view === "project:1" ? "Mobile App" : "Operations",
    countText: filtered ? `${samples.filter((s) => shown(s, asked, marks)).length} of ${count(view)} issues` : `${count(view)} issues`,
    filtered,
    sort: sortInfo(query.sort, query.reverse),
    group: groupInfo(query.group),
    dayEndsInMs: null,
    filters: filterInfo(members, query.filters, marks),
    rows,
    selectedId: found !== undefined
      ? found.id
      : query.selectedIndex === undefined || query.selectedIndex === null
        ? (rows.find((r) => !r.dimmed) ?? rows[0])?.id ?? null
        : (rows[Math.min(query.selectedIndex, Math.max(rows.length - 1, 0))]?.id ?? null),
    closeable,
    views: [item("mine", "My Issues"), item("all", "All Issues")],
    projects: samples.length === 0 ? [] : [item("project:1", "Mobile App"), item("project:2", "Operations")],
    hasSaved: samples.length > 0,
    empty:
      rows.length > 0
        ? null
        : samples.length === 0
          ? { text: "No issues are saved yet. Run a sync to load them from Jira.", action: "sync" }
          : filtered && count(view) > 0
          ? { text: "No issues match these filters", action: "clearFilters" }
          : { text: "No issues in this view.", action: "allIssues" },
    attention: null,
    staleText: null,
  };
}

/** What `Session.readChoices` answers, made from the samples of the view. */
export function sampleChoices(query: ChoicesQuery, samples: readonly Sample[] = SAMPLES, revision = 1): ChoiceList {
  const known = query.view === "mine" || query.view === "all" || query.view === "project:1" || query.view === "project:2";
  return choiceList(samples.filter((s) => inView(s, known ? query.view : "mine")), query, revision, marksFor(samples));
}

/** A sync status for the stand-in. */
export function sampleStatus(overrides: Partial<SyncStatus> = {}): SyncStatus {
  return {
    state: "idle",
    summary: "Synced 26 issues and 1 context issue at 2026-11-28T09:30:00Z.",
    needsFullSync: false,
    progress: null,
    lastSuccess: { startedAt: "2026-11-28T09:30:00Z", startedText: "09:30", finishedAt: "2026-11-28T09:30:04Z", finishedText: "09:30", issues: 26, contextIssues: 1, projects: 2, warnings: [] },
    lastFailure: null,
    accountId: "stand-in-account-0001",
    accountName: "Test Person",
    revision: 1,
    problem: null,
    manual: false,
    busy: false,
    queued: false,
    paused: false,
    sidebarText: "Synced at 09:30.",
    ...overrides,
  };
}

/** The layouts, for tests that go through both. */
export const LAYOUTS: readonly Layout[] = ["tree", "status"];
