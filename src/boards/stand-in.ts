// A stand-in for the board calls of a `Session` (Planning and Sprint), for tests and for the screenshot app. It answers from a small
// made-up world, records what was asked, and lets a test hold or fail a prepare. It is test support: the real rules are in Rust
// (`ext/jira/src/agile/`, with Rust tests). It follows them only as far as the TSX tests need (a label, assignee and epic filter,
// closed groups, lanes with targets). It never touches the network, a file, a token or a database.

import type {
  BoardCard,
  BoardChoicesQuery,
  BoardLane,
  BoardPicker,
  BoardRow,
  BoardStepRequest,
  BoardStepResult,
  BoardSummary,
  ChoiceList,
  Filters,
  IssueFacts,
  PlanItem,
  PlanningMove,
  PlanningMoveRequest,
  PlanningQuery,
  PlanningRead,
  PullMark,
  ScreenKind,
  SprintQuery,
  SprintRead,
  StatusKind,
} from "jira";

import type { BoardsSession } from "./session";

/** One made-up issue on a board. `column` is the index of its column, or `unmapped`, `unknown` or `unavailable`. */
export interface BoardIssue {
  id: string;
  key: string;
  title: string;
  status: string;
  kind: StatusKind;
  column: number | "unmapped" | "unknown" | "unavailable";
  labels?: string[];
  epic?: { id: string; title: string };
  points?: string;
  assignee?: { id: string; name: string };
  /** The due date as Rust writes it, such as `Nov 30`. Left out: none. */
  due?: string;
  blocked?: boolean;
  /** The pull request marker as Rust writes it (story 6.11). Left out: none. */
  pulls?: PullMark;
  /** Only the board holds it: the pane says so. */
  boardOnly?: boolean;
}

export interface MadeUpSprint {
  id: number;
  name: string;
  state: "active" | "future" | "closed";
  issues: string[];
}

export interface BoardWorld {
  projects: { key: string; name: string }[];
  boards: BoardSummary[];
  /** The state of each board that has no data. Default: `ready`. */
  screens?: Record<number, ScreenKind>;
  columns: string[];
  sprints: MadeUpSprint[];
  backlog: string[];
  /** The epic of the sidebar is done. */
  doneEpic?: boolean;
  /** The epic "Faster sync" says that its older done work is not counted. */
  olderMissing?: boolean;
  issues: Record<string, BoardIssue>;
}

/** The place text for `moveIssues` from a group ID: `backlog` stays, `sprint:<ID>` becomes `sprint-<ID>`. */
const placeOf = (id: string): string => (id === "backlog" ? "backlog" : `sprint-${id.slice("sprint:".length)}`);

const board = (id: number, name: string, extra: Partial<BoardSummary> = {}): BoardSummary => ({
  id,
  name,
  kind: "scrum",
  projectKey: "APP",
  projectName: "App",
  wanted: false,
  state: "ready",
  notListed: false,
  hasData: true,
  syncedAt: "2026-11-29T10:00:00Z",
  problem: null,
  problemAt: null,
  text: "Synced at 10:00.",
  ...extra,
});

const issue = (id: string, title: string, column: BoardIssue["column"], extra: Partial<BoardIssue> = {}): BoardIssue => ({
  id,
  key: `APP-${id}`,
  title,
  status: "To do",
  kind: "todo",
  column,
  ...extra,
});

/** A board with two sprints (one active, one future), a backlog, three columns and a few issues. All names are made up. */
export function sampleWorld(): BoardWorld {
  const epic = { id: "50", title: "Faster sync" };
  return {
    projects: [{ key: "APP", name: "App" }],
    boards: [board(7, "App board", { wanted: true }), board(8, "Roadmap", { kind: "kanban", state: "unsupported", hasData: false, syncedAt: null, text: "This is a kanban board. proji supports scrum boards only for now." }),
      board(9, "New board", { wanted: true, hasData: false, syncedAt: null, text: "Waiting for the first sync of this board." }),
      board(10, "Private board", { state: "notPermitted", hasData: false, syncedAt: null, text: "Jira refused access to this board (403). The account may not have a Jira Software licence." }),
      board(11, "Team board", { kind: "simple", wanted: true, hasData: false, syncedAt: null, problem: "no_sprints", text: "This board has no sprints, so there is nothing to show yet." }),
      board(12, "Offline board", { wanted: true, hasData: false, syncedAt: null, problem: "offline", text: "The last try at 10:00 failed: Jira could not be reached. No data is saved for this board yet." }),
    ],
    screens: { 8: "unsupported", 9: "neverSynced", 10: "noPermission", 11: "noSprints", 12: "failed" },
    columns: ["To do", "Doing", "Done"],
    sprints: [
      { id: 1, name: "Sprint 14", state: "active", issues: ["1", "2", "3", "4"] },
      { id: 2, name: "Sprint 15", state: "future", issues: ["5"] },
      { id: 3, name: "Sprint 13", state: "closed", issues: ["9"] },
    ],
    backlog: ["1", "6", "7"],
    issues: {
      "1": issue("1", "Keep the selected issue", 0, { epic, points: "3", labels: ["sync"], assignee: { id: "u1", name: "Ada Lovelace" }, pulls: { tone: "declined", label: "", tip: "1 pull request, declined" } }),
      "2": issue("2", "Retry after a rate limit", 1, { status: "In progress", kind: "progress", epic, points: "5", blocked: true }),
      "3": issue("3", "Save the selected ID", 2, { status: "Done", kind: "done", points: "2", labels: ["sync"] }),
      "4": issue("4", "Odd status", "unmapped", { status: "Waiting", points: "No estimate" }),
      "5": issue("5", "Plan the next release", 0, { points: "8", boardOnly: true }),
      "6": issue("6", "Document the keys", 0, { points: "1" }),
      "7": issue("7", "Gone issue", "unavailable"),
      "9": issue("9", "An old issue", 2, { status: "Done", kind: "done" }),
    },
  };
}

export interface BoardsStandInOptions {
  world?: BoardWorld;
  /** Called at the start of each `preparePlanning` or `prepareSprint`: a promise that a test holds, or `null`. */
  hold?: () => Promise<void> | null;
  /** Makes a prepare reject while it returns true. */
  fail?: () => boolean;
  /** `setBoardWanted` refuses with this outcome. */
  refuse?: "tooMany" | "unsupported";
  /** What the clock says about a new day: a card or an item is stale while it returns true. */
  stale?: () => boolean;
}

const marker = (text: string) => ({ label: "1", tip: `1 open blocker. ${text}` });

/** `1 issue`, `5 issues`, like Rust's `views::text::issues`. */
const issuesText = (count: number) => (count === 1 ? "1 issue" : `${count} issues`);

/** The words for a group's state, like Rust's `GroupKind::state_text`: future sprints say `Planned`. */
const groupStateText = (kind: "active" | "future" | "backlog") => (kind === "active" ? "Active" : kind === "future" ? "Planned" : "");

/** `1 issue has no estimate`, `3 issues have no estimate`, like Rust's points note. */
const missingText = (count: number) => (count === 1 ? "1 issue has no estimate" : `${count} issues have no estimate`);

/** The numeric points of a made-up issue, or `null` when it has no estimate. */
function numericPoints(world: BoardWorld, id: string): number | null {
  const issue = world.issues[id];
  if (issue === undefined || issue.column === "unavailable") return null;
  if (issue.points === undefined || issue.points === null) return null;
  const value = Number(issue.points);
  return Number.isFinite(value) ? value : null;
}

/** The points of a list of issues, like Rust's `PointsUnit::Field`: the matching amount of the whole
 * amount when a filter is on, else the whole amount, with what is missing. */
function pointsText(world: BoardWorld, matching: readonly string[], all: readonly string[], filtered: boolean): string {
  const sum = (ids: readonly string[]) => ids.reduce((total, id) => total + (numericPoints(world, id) ?? 0), 0);
  const missing = all.filter((id) => world.issues[id] !== undefined && world.issues[id]!.column !== "unavailable" && numericPoints(world, id) === null).length;
  const amounts = filtered ? `${sum(matching)} of ${sum(all)}` : `${sum(all)}`;
  return `${amounts} Story Points${missing > 0 ? `, ${missingText(missing)}` : ""}`;
}

/** Why the rows cannot be reordered while they are grouped (Rust's words in the app). */
export const RANK_OFF = "Reordering is off while issues are grouped by person.";

/** The stand-in. `session` has the board calls; the rest is for the test. */
export function createBoardsStandIn(options: BoardsStandInOptions = {}) {
  const world = options.world ?? sampleWorld();
  let revision = 1;
  const wanted = new Set(world.boards.filter((one) => one.wanted).map((one) => one.id));
  const calls = { picker: 0, setWanted: [] as { board: number; wanted: boolean }[], refresh: [] as number[], planning: [] as PlanningQuery[], sprint: [] as SprintQuery[], items: 0, cards: 0 };
  let items = new Map<string, PlanItem>();
  let order: string[] = [];
  let planningId = 0;
  let planningBoard = 0;
  let planningByPerson = false;
  let cards = new Map<string, BoardCard>();
  let lanes: BoardLane[] = [];
  let sprintId = 0;

  const summary = (id: number) => world.boards.find((one) => one.id === id) ?? null;
  const screenOf = (id: number) => {
    const found = summary(id);
    const kind: ScreenKind = found === null ? "notFound" : (world.screens?.[id] ?? "ready");
    return {
      kind,
      board: id,
      name: found?.name ?? "",
      project: found?.projectKey ?? null,
      wanted: wanted.has(id),
      text: kind === "ready" ? "Synced at 10:00." : (found?.text ?? "This board is not saved. Choose another board."),
      banner: found !== null && found.problem !== null && found.problem !== undefined ? found.text : null,
      ageText: found?.syncedAt !== null && found?.syncedAt !== undefined ? "Saved data from 10:00" : "",
      syncingText: "proji is reading this board from Jira for the first time. This can take a while.",
    };
  };

  const matches = (iss: BoardIssue, filters: Filters): boolean => {
    if (filters.labels.length > 0 && !filters.labels.some((one) => (iss.labels ?? []).map((l) => `label:${l}`).includes(one) || (one === "none" && (iss.labels ?? []).length === 0))) return false;
    if (filters.assignees.length > 0 && !filters.assignees.some((one) => one === `user:${iss.assignee?.id}` || (one === "none" && iss.assignee === undefined))) return false;
    if (filters.epics.length > 0 && !filters.epics.some((one) => one === `epic:${iss.epic?.id}` || (one === "none" && iss.epic === undefined))) return false;
    return true;
  };
  const filterInfo = (filters: Filters) => ({
    active: filters.labels.length + filters.assignees.length + filters.epics.length > 0,
    chips: [
      ...filters.epics.map((id) => ({ kind: "epic" as const, id, text: `Epic: ${id}`, missing: false, name: `Remove filter Epic: ${id}` })),
      ...filters.labels.map((id) => ({ kind: "label" as const, id, text: `Label: ${id.replace("label:", "")}`, missing: false, name: `Remove filter Label: ${id}` })),
      ...filters.assignees.map((id) => ({ kind: "assignee" as const, id, text: `Assignee: ${id}`, missing: false, name: `Remove filter Assignee: ${id}` })),
    ],
    // Rust's titles (`views/choices.rs:123`, `epic.rs:54`); the types of Planning and Sprint are these three.
    kinds: ([["epic", "Epic"], ["label", "Label"], ["assignee", "Assignee"]] as const).map(([kind, title]) => ({ kind, title, chosen: 0, chosenText: "", name: title })),
    clearText: "Clear filters",
  });

  /** The words of the fields that a person can show, as `agile/fields.rs` writes them. */
  function fieldsOf(iss: BoardIssue | undefined): BoardRow["fields"] {
    if (iss === undefined || iss.column === "unavailable") return { assignee: "", assigneeSpoken: "", due: "", dueSpoken: "", labels: "", labelsSpoken: "" };
    const assignee = iss.assignee?.name ?? "Unassigned";
    const labels = (iss.labels ?? []).join(", ");
    const due = iss.due === undefined ? "" : `Due ${iss.due}`;
    return { assignee, assigneeSpoken: `Assignee: ${assignee}.`, due, dueSpoken: due === "" ? "No due date." : `${due}.`, labels, labelsSpoken: labels === "" ? "No labels." : `Labels: ${labels}.` };
  }

  // Rust's order has its own tests. Here: A to Z, then the issues with nobody, then the ones that are not available.
  const personOf = (one: string) => (world.issues[one] === undefined || world.issues[one]!.column === "unavailable" ? "Not available" : fieldsOf(world.issues[one]).assignee);
  const personPlace = (name: string) => (name === "Not available" ? "3" : name === "Unassigned" ? "2" : `1${name}`);
  const byPeople = (ids: string[]) => ids.slice().sort((a, b) => personPlace(personOf(a)).localeCompare(personPlace(personOf(b))));

  function rowOf(group: string, id: string): BoardRow {
    const iss = world.issues[id];
    const unavailable = iss === undefined || iss.column === "unavailable";
    return {
      id: `${group}/${id}`,
      status: unavailable ? "" : iss!.status,
      statusKind: iss?.kind ?? "unknown",
      key: unavailable ? "" : iss!.key,
      title: unavailable ? "Not available" : iss!.title,
      fields: fieldsOf(iss),
      blocked: iss?.blocked === true ? marker("Blocked by APP-9") : null,
      blockedUnknown: null,
      blocking: null,
      pulls: iss?.pulls ?? null,
      epic: unavailable ? "" : (iss!.epic?.title ?? "No epic"),
      points: unavailable ? null : (iss!.points ?? null),
      unavailable,
      moveNote: null,
      name: unavailable ? "Issue not available" : `${iss!.key}, ${iss!.title}. Status: ${iss!.status}.`,
    };
  }

  function preparePlanning(query: PlanningQuery): PlanningRead {
    const screen = screenOf(query.board);
    planningId++;
    planningBoard = query.board;
    planningByPerson = query.byPerson;
    items = new Map();
    order = [];
    const groups: string[] = [];
    const show = screen.kind === "ready";
    const filtered = query.filters.labels.length + query.filters.assignees.length + query.filters.epics.length > 0;
    const matchingIds = new Set<string>();
    const make = (id: string, title: string, kind: "active" | "future" | "backlog", ids: string[]) => {
      groups.push(id);
      const collapsed = query.collapsed.includes(id);
      const rows = ids.filter((one) => world.issues[one] === undefined || world.issues[one]!.column === "unavailable" || matches(world.issues[one]!, query.filters));
      rows.forEach((one) => matchingIds.add(one));
      // Rust's rules have their own tests (`agile/hide.rs`).
      const visible = rows.filter((one) => !(query.hideIssues && world.issues[one]?.kind === "done"));
      const hiddenText = visible.length === rows.length ? "" : `${rows.length - visible.length} completed hidden`;
      const count = filtered ? `${rows.length} of ${issuesText(ids.length)}` : issuesText(ids.length);
      const state = groupStateText(kind);
      const dates = kind === "backlog" ? "" : "Nov 23 – Dec 2";
      const metaText = [state, dates, count, collapsed ? hiddenText : ""].filter((part) => part !== "").join(" · ");
      const points = pointsText(world, rows, ids, filtered);
      const name = `${[title, state, dates, count, points, hiddenText, collapsed ? "Collapsed" : "Expanded"].filter((part) => part !== "").join(". ")}.`;
      items.set(id, { id, kind: "group", stale: false, issueId: null, group: { id, place: placeOf(id), kind, title, metaText, pointsText: points, collapsed, name }, person: null, row: null, text: null });
      order.push(id);
      if (collapsed) return;
      if (visible.length === 0) {
        const empty = `empty:${id}`;
        items.set(empty, { id: empty, kind: "empty", stale: false, issueId: null, group: null, person: null, row: null, text: ids.length === 0 ? "This sprint has no issues." : hiddenText !== "" ? "Only completed issues are here, and they are hidden." : "No issue of this group matches the filters." });
        order.push(empty);
      }
      const sorted = query.byPerson ? byPeople(visible) : visible;
      let last: string | null = null;
      for (const one of sorted) {
        const title = personOf(one);
        if (query.byPerson && title !== last) {
          last = title;
          const heading = `person:${id}:${title}`;
          const under = visible.filter((other) => personOf(other) === title).length;
          items.set(heading, { id: heading, kind: "person", stale: false, issueId: null, group: null, person: { title, count: under, name: `${title}, ${issuesText(under)}` }, row: null, text: null });
          order.push(heading);
        }
        const row = rowOf(id, one);
        items.set(row.id, { id: row.id, kind: "row", stale: false, issueId: row.unavailable ? null : one, group: null, person: null, row, text: null });
        order.push(row.id);
      }
      if (visible.length > 0 && hiddenText !== "") {
        const note = `hidden:${id}`;
        const gone = rows.length - visible.length;
        items.set(note, { id: note, kind: "empty", stale: false, issueId: null, group: null, person: null, row: null, text: gone === 1 ? "1 completed issue is hidden." : `${gone} completed issues are hidden.` });
        order.push(note);
      }
    };
    if (show) {
      for (const sprint of world.sprints.filter((one) => one.state === "active")) make(`sprint:${sprint.id}`, sprint.name, "active", sprint.issues);
      for (const sprint of world.sprints.filter((one) => one.state === "future")) make(`sprint:${sprint.id}`, sprint.name, "future", sprint.issues);
      make("backlog", "Backlog", "backlog", world.backlog);
    }
    const selectable = order.filter((id) => !["empty", "person"].includes(items.get(id)!.kind));
    const selected = query.selected !== null && query.selected !== undefined && selectable.includes(query.selected) ? query.selected : (selectable[Math.min(query.selectedIndex ?? 0, selectable.length - 1)] ?? null);
    const members = new Set([...world.sprints.flatMap((sprint) => sprint.issues), ...world.backlog]);
    const countText = filtered ? `${matchingIds.size} of ${issuesText(members.size)}` : issuesText(members.size);
    return {
      prepared: planningId,
      revision,
      screen,
      items: show ? order.slice() : [],
      groups,
      epics: show
        ? [
            ...(query.hideEpics && world.doneEpic === true && !query.filters.epics.includes("epic:50") ? [] : [{ id: "epic:50", filter: "epic:50", title: "Faster sync", key: "APP-50", progressText: "1/2", percent: 50, note: world.olderMissing === true ? "Older done work not counted" : null, name: "Faster sync. 1 of 2 done." }]),
            { id: "epic:none", filter: "none", title: "No epic", key: null, progressText: "0/3", percent: 0, name: "No epic. 0 of 3 done." },
          ]
        : [],
      epicsHidden: show && query.hideEpics && world.doneEpic === true && !query.filters.epics.includes("epic:50") ? "1 completed epic hidden" : null,
      filters: filterInfo(query.filters),
      rankOff: query.byPerson ? RANK_OFF : null,
      selected,
      selectedIssue: selected === null ? null : (items.get(selected)?.issueId ?? null),
      selectedIndex: selected === null ? null : order.indexOf(selected),
      countText,
      dayEndsInMs: 3_600_000,
    };
  }

  function stepPlanning(request: BoardStepRequest): BoardStepResult {
    const none: BoardStepResult = { stale: false, select: null, issueId: null, index: null, lane: null, toggle: null };
    if (request.prepared !== planningId) return { ...none, stale: true };
    const selectable = order.filter((id) => !["empty", "person"].includes(items.get(id)!.kind));
    const at = request.selected === null || request.selected === undefined ? -1 : selectable.indexOf(request.selected);
    const go = (id: string | undefined): BoardStepResult => (id === undefined ? none : { ...none, select: id, issueId: items.get(id)?.issueId ?? null, index: order.indexOf(id) });
    const item = request.selected === null || request.selected === undefined ? undefined : items.get(request.selected);
    switch (request.kind) {
      case "next":
        return go(selectable[at + 1] ?? (at < 0 ? selectable[0] : undefined));
      case "previous":
        return go(at <= 0 ? (at < 0 ? selectable[0] : undefined) : selectable[at - 1]);
      case "first":
        return go(selectable[0]);
      case "last":
        return go(selectable[selectable.length - 1]);
      case "locate":
        return go(order.find((id) => items.get(id)!.issueId === request.issue));
      case "toggle":
        return item?.group ? { ...none, toggle: { id: item.id, open: item.group.collapsed } } : none;
      case "right":
        if (item?.group) return item.group.collapsed ? { ...none, toggle: { id: item.id, open: true } } : go(selectable[at + 1]);
        return none;
      case "left":
        if (item?.group) return item.group.collapsed ? none : { ...none, toggle: { id: item.id, open: false } };
        if (item?.row) return go(selectable.slice(0, at).reverse().find((id) => items.get(id)!.kind === "group"));
        return none;
    }
  }

  function prepareSprint(query: SprintQuery): SprintRead {
    const screen = screenOf(query.board);
    sprintId++;
    cards = new Map();
    lanes = [];
    const base = { prepared: sprintId, revision, screen, sprints: [] as SprintRead["sprints"], limitText: "Only the newest 5 closed sprints are synced. Older ones are not shown.", filters: filterInfo(query.filters), dayEndsInMs: 3_600_000 };
    if (screen.kind !== "ready") return { ...base, notice: null, emptyText: null, sprint: null, header: null, lanes: [], selected: null, selectedIssue: null, selectedLane: null, selectedIndex: null };
    const active = world.sprints.filter((one) => one.state === "active");
    const chosen = world.sprints.find((one) => one.id === query.current) ?? world.sprints.find((one) => one.id === query.lastActive && one.state === "active") ?? active[0] ?? null;
    const sprints = (["active", "future", "closed"] as const).flatMap((state) => world.sprints.filter((one) => one.state === state)).map((one) => ({ id: one.id, title: one.name, stateText: one.state === "future" ? "Planned" : one.state === "active" ? "Active" : "Closed", datesText: "Nov 23 – Dec 2", current: one.id === chosen?.id, active: one.state === "active", name: `${one.name}. ${one.state}.` }));
    if (chosen === null) return { ...base, sprints, notice: "This board has no active sprint", emptyText: null, sprint: null, header: null, lanes: [], selected: null, selectedIssue: null, selectedLane: null, selectedIndex: null };
    const wantedLanes: { lane: number; kind: BoardLane["kind"]; id: string; title: string; ids: string[]; max?: number }[] = world.columns.map((name, at) => ({ lane: at, kind: "column", id: String(at), title: name, ids: [], max: at === 0 ? 1 : undefined }));
    const groups = [["unmapped", "Not in a column"], ["unknown", "Status not known"], ["unavailable", "Not available"]] as const;
    for (const [at, [id, title]] of groups.entries()) wantedLanes.push({ lane: world.columns.length + at, kind: id, id, title, ids: [] });
    let total = 0;
    for (const id of chosen.issues) {
      const iss = world.issues[id];
      const column = iss === undefined ? "unavailable" : iss.column;
      total++;
      if (iss !== undefined && column !== "unavailable" && !matches(iss, query.filters)) continue;
      if (iss === undefined || (column === "unavailable" && (query.filters.labels.length > 0 || query.filters.epics.length > 0 || query.filters.assignees.length > 0))) continue;
      const lane = typeof column === "number" ? wantedLanes[column] : wantedLanes.find((one) => one.id === column);
      lane?.ids.push(id);
    }
    const shown = wantedLanes.filter((one) => one.kind === "column" || one.ids.length > 0);
    lanes = shown.map((one) => ({
      lane: one.lane,
      kind: one.kind,
      id: one.id,
      statusIds: one.kind === "column" ? [`c${one.lane + 1}`] : [],
      title: one.title,
      note: one.kind === "column" ? null : `These issues are ${one.id}.`,
      countText: issuesText(one.ids.length),
      limitText: one.max === undefined ? "" : `Max ${one.max}`,
      verdict: one.max !== undefined && chosen.issues.filter((id) => world.issues[id]?.column === one.lane).length > one.max ? "broken" : "passed",
      warning: one.max !== undefined && chosen.issues.filter((id) => world.issues[id]?.column === one.lane).length > one.max ? `${one.title} has more issues than its maximum of ${one.max}` : null,
      name: `${one.title}. ${issuesText(one.ids.length)}.`,
      cards: query.byPerson ? byPeople(one.ids) : one.ids,
      items: [],
      people: [],
    }));
    for (const lane of lanes) {
      for (const id of lane.cards) {
        const title = personOf(id);
        if (query.byPerson && lane.people.at(-1)?.person.title !== title) {
          const count = lane.cards.filter((other) => personOf(other) === title).length;
          const heading = `person:${lane.id}:${title}`;
          lane.people.push({ id: heading, at: lane.items.length, person: { title, count, name: `${title}, ${issuesText(count)}` } });
          lane.items.push(heading);
        }
        lane.items.push(id);
      }
    }
    for (const lane of lanes) {
      lane.cards.forEach((id, place) => {
        const iss = world.issues[id];
        const unavailable = iss === undefined || iss.column === "unavailable";
        cards.set(id, { id, issueId: unavailable ? null : id, stale: false, key: unavailable ? "" : iss!.key, title: unavailable ? "Not available" : iss!.title, status: iss?.status ?? "", statusKind: iss?.kind ?? "unknown", blocked: iss?.blocked === true ? marker("Blocked by APP-9") : null, blockedUnknown: null, blocking: null, pulls: iss?.pulls ?? null, epic: iss?.epic?.title ?? "No epic", points: iss?.points ?? null, assignee: iss?.assignee?.name ?? "Unassigned", fields: fieldsOf(iss), unavailable, moveNote: null, lane: lane.lane, place, name: `${iss?.key ?? "Issue"}, ${iss?.title ?? "not available"}.` });
      });
    }
    const first = lanes.find((lane) => lane.cards.length > 0)?.cards[0] ?? null;
    const selected = query.selected !== null && query.selected !== undefined && cards.has(query.selected) ? query.selected : first;
    const available = chosen.issues.filter((id) => world.issues[id] !== undefined && world.issues[id]!.column !== "unavailable");
    const donePoints = available.filter((id) => world.issues[id]!.kind === "done").reduce((total, id) => total + (numericPoints(world, id) ?? 0), 0);
    const allPoints = available.reduce((total, id) => total + (numericPoints(world, id) ?? 0), 0);
    const missingEstimates = available.filter((id) => numericPoints(world, id) === null).length;
    const points = `${donePoints} of ${allPoints} Story Points done${missingEstimates > 0 ? `, ${missingText(missingEstimates)}` : ""}`;
    const blockedCount = available.filter((id) => world.issues[id]!.blocked === true).length;
    const blocked = blockedCount === 0 ? "No issue is blocked" : blockedCount === 1 ? "1 issue blocked" : `${blockedCount} issues blocked`;
    const daysLeft = chosen.state === "active" ? "3 days left" : "";
    const closedWarning = chosen.state === "closed" ? "This sprint is closed. These totals may not match Jira's report." : null;
    return {
      ...base,
      sprints,
      notice: null,
      emptyText: chosen.issues.length === 0 ? "This sprint has no issues." : cards.size === 0 ? "No issue of this sprint matches the filters." : null,
      sprint: chosen.id,
      header: { title: chosen.name, datesText: "Nov 23 – Dec 2", daysLeftText: daysLeft, pointsText: points, blockedText: blocked, closedWarning, notAvailableText: null, name: `${[chosen.name, "Nov 23 – Dec 2", daysLeft, points, blocked, closedWarning].filter((part) => part !== "" && part !== null).join(". ")}.` },
      lanes,
      selected,
      selectedIssue: selected === null ? null : (cards.get(selected)?.issueId ?? null),
      selectedLane: selected === null ? null : (cards.get(selected)?.lane ?? null),
      selectedIndex: selected === null ? null : (cards.get(selected)?.place ?? null),
    };
  }

  function stepSprint(request: BoardStepRequest): BoardStepResult {
    const none: BoardStepResult = { stale: false, select: null, issueId: null, index: null, lane: null, toggle: null };
    if (request.prepared !== sprintId) return { ...none, stale: true };
    const go = (id: string | undefined): BoardStepResult => {
      const card = id === undefined ? undefined : cards.get(id);
      return card === undefined ? none : { ...none, select: card.id, issueId: card.issueId ?? null, index: card.place, lane: card.lane };
    };
    const filled = lanes.filter((lane) => lane.cards.length > 0);
    const here = request.selected === null || request.selected === undefined ? undefined : cards.get(request.selected);
    if (request.kind === "locate") return go(request.issue === null || request.issue === undefined ? undefined : cards.has(request.issue) ? request.issue : undefined);
    if (here === undefined || request.kind === "first") return go(filled[0]?.cards[0]);
    const at = filled.findIndex((lane) => lane.lane === here.lane);
    switch (request.kind) {
      case "next":
        return go(filled[at]?.cards[here.place + 1]);
      case "previous":
        return go(filled[at]?.cards[here.place - 1]);
      case "right":
      case "left": {
        const lane = filled[at + (request.kind === "right" ? 1 : -1)];
        return go(lane?.cards[Math.min(here.place, (lane?.cards.length ?? 1) - 1)]);
      }
      case "last":
        return go(filled[filled.length - 1]?.cards.at(-1));
      default:
        return none;
    }
  }

  const factsOf = (id: string): IssueFacts | null => {
    const iss = world.issues[id];
    if (iss === undefined || iss.column === "unavailable") return null;
    return { key: iss.key, title: iss.title, statusKind: iss.kind, statusName: iss.status, parentKey: iss.epic === undefined ? "" : "APP-50", dateText: "Nov 20", updatedText: "Nov 27", dueText: "", labelsText: (iss.labels ?? []).join(", "), note: iss.boardOnly === true ? "Only the board has this issue. Its details are not saved, so only what the board data holds shows here." : null };
  };
  const choicesOf = (query: BoardChoicesQuery): ChoiceList => {
    const labels = [...new Set(Object.values(world.issues).flatMap((one) => one.labels ?? []))];
    const choices = query.kind === "label" ? labels.map((label) => ({ id: `label:${label}`, text: label, detail: null, count: 1, countText: "1 issue", none: false, selected: query.selected.includes(`label:${label}`), missing: false, name: label })) : query.kind === "epic" ? [{ id: "epic:50", text: "APP-50 Faster sync", detail: null, count: 2, countText: "2 issues", none: false, selected: query.selected.includes("epic:50"), missing: false, name: "APP-50 Faster sync" }] : [{ id: "user:u1", text: "Ada Lovelace", detail: null, count: 1, countText: "1 issue", none: false, selected: query.selected.includes("user:u1"), missing: false, name: "Ada Lovelace" }];
    return { revision, kind: query.kind, title: query.kind, placeholder: "Search", choices, total: choices.length, cutText: null, emptyText: "No values in this view.", note: null };
  };

  async function gate(): Promise<void> {
    const held = options.hold?.();
    if (held !== null && held !== undefined) await held;
    if (options.fail?.() === true) throw new Error("The saved issues could not be read.");
  }

  const session: BoardsSession = {
    readBoardPicker(project) {
      calls.picker++;
      const known = world.projects.some((one) => one.key === project);
      const boards = known ? world.boards.map((one) => ({ ...one, wanted: wanted.has(one.id) })) : [];
      return Promise.resolve<BoardPicker>({ revision, projects: world.projects, project: known ? project : null, boards, listText: null, wanted: world.boards.filter((one) => wanted.has(one.id)).map((one) => ({ ...one, wanted: true })), limit: 5, noProjectText: "No project is saved yet. Run a sync to load your projects from Jira, then choose a board.", noBoardsText: "Jira lists no board for this project, or the boards were not read yet." });
    },
    setBoardWanted(id, want) {
      calls.setWanted.push({ board: id, wanted: want });
      if (want && options.refuse !== undefined) {
        const text = options.refuse === "tooMany" ? "At most 5 boards are synced at once. Stop syncing one board first." : "This board type is not supported yet, so proji cannot sync it. Only scrum boards are synced.";
        return Promise.resolve({ board: id, outcome: options.refuse, text });
      }
      if (summary(id)?.state === "unsupported" && want) return Promise.resolve({ board: id, outcome: "unsupported", text: "This board type is not supported yet, so proji cannot sync it. Only scrum boards are synced." });
      if (want) wanted.add(id);
      else wanted.delete(id);
      return Promise.resolve({ board: id, outcome: "set", text: null });
    },
    refreshBoard(id) {
      calls.refresh.push(id);
      return Promise.resolve({ board: id, outcome: "started", text: null });
    },
    async preparePlanning(query) {
      calls.planning.push(query); // recorded when the read starts, like a call that Rust has begun: a held read counts
      await gate();
      return preparePlanning(query);
    },
    planningItem(id) {
      calls.items++;
      const item = items.get(id) ?? null;
      return item === null ? null : { ...item, stale: options.stale?.() === true };
    },
    planningStep: stepPlanning,
    planningMove: (request: PlanningMoveRequest): PlanningMove => {
      const stale = (title: string, whatToDo: string): PlanningMove => ({ stale: true, request: null, title, whatToDo, screenName: title });
      const bad = (): PlanningMove => ({ stale: false, request: null, title: "Cannot send this move", whatToDo: "Choose the issues, the place they go to and where to put them, then try again. Nothing was sent.", screenName: "Move cannot be sent" });
      const nothing = (): PlanningMove => ({ stale: false, request: null, title: "Nothing to change", whatToDo: "The issues are in this order already. Nothing was sent.", screenName: "Nothing to change, nothing sent" });
      if (request.prepared !== planningId || request.revision !== revision) return stale("The board has changed", "An issue is not where you saw it. Refresh the board and choose again. Nothing was sent.");
      if (request.rows.length === 0 || request.rows.length > 1000) return bad();
      // Every row names its group: all rows must share one. The stand-in has no hidden rows,
      // so the visible order is the full order; unavailable rows cannot be moved.
      const parts = request.rows.map((row) => row.split("/"));
      const group = parts[0]![0]!;
      if (parts.some((part) => part[0] !== group || part[1] === undefined || part[1] === "")) return bad();
      const visible = order
        .map((id) => items.get(id))
        .filter((item) => item !== undefined && item.kind === "row" && item.id.startsWith(`${group}/`))
        .map((item) => item!.issueId as string);
      const blockAt = [...new Set(parts.map((part) => part[1]!))].map((issue) => visible.indexOf(issue));
      if (blockAt.some((at) => at < 0)) return bad();
      if (parts.some((part) => world.issues[part[1]!] === undefined || world.issues[part[1]!]!.column === "unavailable")) return bad();
      blockAt.sort((a, b) => a - b);
      const block = blockAt.map((at) => visible[at]!);
      const moved = new Set(block);
      const place = placeOf(group);
      if (request.kind === "place") {
        if (request.toPlace === undefined || request.toPlace === null || request.toPlace === place) return bad();
        const targets = order
          .map((id) => items.get(id))
          .filter((item) => item !== undefined && item.kind === "group")
          .map((item) => placeOf(item!.id));
        if (!targets.includes(request.toPlace)) return bad();
        return { stale: false, request: { board: planningBoard, issues: block, fromPlaces: block.map(() => place), toPlace: request.toPlace, before: null, after: null }, title: "", whatToDo: "", screenName: "" };
      }
      if (request.toPlace !== undefined && request.toPlace !== null) return bad();
      if (planningByPerson) return { stale: false, request: null, title: "Reordering is off", whatToDo: "The issues are grouped by person.", screenName: "Reordering is off" };
      const rest = visible.filter((id) => !moved.has(id));
      const rank = (before: string | null, after: string | null): PlanningMove => {
        if (before === null && after === null) return nothing();
        const anchor = (before ?? after)!;
        const at = rest.indexOf(anchor);
        const next = [...rest.slice(0, at + (after === null ? 0 : 1)), ...block, ...rest.slice(at + (after === null ? 0 : 1))];
        if (next.join() === visible.join()) return nothing();
        return { stale: false, request: { board: planningBoard, issues: block, fromPlaces: block.map(() => place), toPlace: place, before, after }, title: "", whatToDo: "", screenName: "" };
      };
      switch (request.kind) {
        case "up": {
          const first = blockAt[0]!;
          const anchor = visible.slice(0, first).reverse().find((id) => !moved.has(id)) ?? null;
          return rank(anchor, null);
        }
        case "down": {
          const last = blockAt[blockAt.length - 1]!;
          const anchor = visible.slice(last + 1).find((id) => !moved.has(id)) ?? null;
          return rank(null, anchor);
        }
        case "first":
          return rest.length === 0 ? nothing() : rank(rest[0]!, null);
        case "last":
          return rest.length === 0 ? nothing() : rank(null, rest[rest.length - 1]!);
        default:
          return bad();
      }
    },
    planningFacts: factsOf,
    planningChoices: choicesOf,
    async prepareSprint(query) {
      calls.sprint.push(query);
      await gate();
      return prepareSprint(query);
    },
    sprintCard(id) {
      calls.cards++;
      const card = cards.get(id) ?? null;
      return card === null ? null : { ...card, stale: options.stale?.() === true };
    },
    sprintStep: stepSprint,
    sprintFacts: factsOf,
    sprintChoices: choicesOf,
  };

  return {
    session,
    calls,
    world,
    /** The saved data changed. */
    bump: () => {
      revision++;
      return revision;
    },
    revision: () => revision,
    wanted: () => [...wanted],
  };
}
