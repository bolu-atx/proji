// A stand-in for the timeline half of a `Session`, for tests and for the screenshot app. It follows
// Rust's rules (`ext/jira/src/timeline*`, with Rust tests) only as far as the TSX tests need: the bar
// shapes, a calculated bracket for a parent with no dates, today's line, month headings, weekend bands in
// the week zoom, blocker lines and markers with a date conflict. Today is 2026-11-29. All data is made up.

import type {
  DetailsRequest,
  FrameRequest,
  MoveRequest,
  Moved,
  StepRequest,
  StepResult,
  TimelineDetails,
  TimelineFrame,
  TimelineQuery,
  TimelineRead,
  ViewRow,
  WireLine,
  WireMarker,
  WireRow,
} from "jira";

import { NO_FILTERS } from "../issues/choices";
import { listQuery, sampleRead, type Sample } from "../issues/sample-data";

/** The made-up today. */
export const TODAY = "2026-11-29";
const DAY_MS = 86_400_000;
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const PPD: Record<string, number> = { week: 24, month: 8, quarter: 3 };
const day = (iso: string) => {
  const [y, m, d] = iso.split("-").map(Number) as [number, number, number];
  return Math.floor(Date.UTC(y, m - 1, d) / DAY_MS);
};
const dateOf = (n: number) => new Date(n * DAY_MS);
const words = (n: number) => `${MONTHS[dateOf(n).getUTCMonth()]} ${dateOf(n).getUTCDate()}`;
const RANGE_FIRST = day(TODAY) - 75;
const RANGE_LAST = day(TODAY) + 105;
const DAYS = RANGE_LAST - RANGE_FIRST + 1;

interface Kept {
  id: number;
  project: string;
  asked: TimelineQuery;
  /** Every issue of the project in tree order, and the rows that show. */
  all: ViewRow[];
  shown: ViewRow[];
  samples: readonly Sample[];
  read: TimelineRead;
}

/** The stand-in. `samples` and `revision` are the saved data now. `onPrepare` and `onFrame` count the calls. */
export function createTimelineStandIn(source: { samples: () => readonly Sample[]; revision: () => number; hold?: () => Promise<void> | null; fail?: () => boolean }) {
  let kept: Kept | null = null;
  let counter = 0;
  const calls = { prepare: 0, frame: 0, move: 0, step: 0 };
  const frames: FrameRequest[] = [];

  const sample = (id: string) => source.samples().find((s) => s.id === id);
  const span = (id: string): { start: number | null; due: number | null; calculated: [number, number] | null } => {
    const s = sample(id);
    const start = s?.start === undefined ? null : day(s.start);
    const due = s?.due === undefined ? null : day(s.due);
    if (start !== null || due !== null || kept === null) return { start, due, calculated: null };
    const below = kept.all.filter((row) => descends(row.id, id)).flatMap((row) => [sample(row.id)?.start, sample(row.id)?.due]).filter((x): x is string => x !== undefined).map(day);
    return { start, due, calculated: below.length === 0 ? null : [Math.min(...below), Math.max(...below)] };
  };
  const descends = (id: string, of: string): boolean => {
    for (let at = kept?.all.find((r) => r.id === id)?.parentRow ?? null; at !== null && at !== undefined; at = kept?.all.find((r) => r.id === at)?.parentRow ?? null) if (at === of) return true;
    return false;
  };
  /** The blocker links as (blocker ID, blocked ID), from each sample's `blockedBy`. */
  const pairs = (): [string, string][] => source.samples().flatMap((s) => (s.blockedBy ?? []).map((blocker): [string, string] => [blocker, s.id]));
  const isDone = (id: string) => sample(id)?.category === "done";

  const rowsFor = (filter: boolean): ViewRow[] => {
    if (kept === null) return [];
    if (!filter) return kept.shown;
    const bare = (id: string) => span(id).start === null && span(id).due === null && span(id).calculated === null;
    const keep = new Set<string>();
    for (const row of kept.shown) if (bare(row.id) || kept.shown.some((other) => descends(other.id, row.id) && bare(other.id))) keep.add(row.id);
    return kept.shown.filter((row) => keep.has(row.id));
  };

  function prepare(query: TimelineQuery): TimelineRead {
    const samples = source.samples();
    const known = samples.some((s) => s.project === query.project);
    const view = `project:${query.project}`;
    const filters = { ...NO_FILTERS, labels: query.filters.labels };
    const all = sampleRead(listQuery(view, "tree"), samples, 1).rows;
    const shownRead = sampleRead(listQuery(view, "tree", { closed: query.closed, filters, filterClosed: query.filterClosed }), samples, 1);
    counter++;
    const members = samples.filter((s) => !s.context && s.project === query.project).length;
    const filtered = query.filters.labels.length + query.filters.epics.length > 0;
    const read: TimelineRead = {
      prepared: counter,
      revision: source.revision(),
      found: known,
      title: query.project === "1" ? "Mobile App" : "Operations",
      countText: filtered ? `${shownRead.rows.filter((r) => !r.dimmed).length} of ${members} issues` : `${members} issues`,
      filtered,
      filters: { ...shownRead.filters, chips: shownRead.filters.chips.filter((c) => c.kind === "label"), kinds: shownRead.filters.kinds.filter((k) => k.kind === "label").concat([{ kind: "epic", title: "Epic", chosen: query.filters.epics.length, chosenText: query.filters.epics.length === 0 ? "" : `${query.filters.epics.length} chosen`, name: "Epic" }]) },
      totalRows: shownRead.rows.length,
      noDatesRows: 0,
      closeable: shownRead.closeable,
      notice: "Closed issues older than 90 days are not included",
      empty: !known ? { kind: "noProject", text: "This project is not saved." } : members === 0 ? { kind: "noIssues", text: "No issues are saved for this project yet." } : shownRead.rows.length === 0 ? { kind: "noMatches", text: "No issues match these filters" } : null,
      noDatesHint: null,
      noneWithoutDates: "Every issue here has dates.",
      selectedId: query.selected !== undefined && query.selected !== null && shownRead.rows.some((r) => r.id === query.selected) ? query.selected : (shownRead.rows[0]?.id ?? null),
      todayText: words(day(TODAY)),
      dayEndsInMs: 3_600_000,
    } as TimelineRead;
    kept = { id: counter, project: query.project, asked: query, all, shown: shownRead.rows, samples, read };
    read.noDatesRows = rowsFor(true).length;
    return read;
  }

  const ok = (n: number) => kept !== null && kept.id === n;
  const widthOf = (zoom: string) => DAYS * (PPD[zoom] ?? 8);
  const clampPos = (pos: number, zoom: string, width: number) => Math.min(Math.max(pos, RANGE_FIRST), Math.max(RANGE_FIRST, RANGE_LAST + 1 - width / (PPD[zoom] ?? 8)));

  function rowOf(row: ViewRow, at: number, selected: string | null, ppd: number): WireRow {
    const s = span(row.id);
    const x = (n: number) => (n - RANGE_FIRST) * ppd;
    let shape: WireRow["shape"] = "noDates";
    let left = 0;
    let width = 0;
    let text = "No dates";
    let warning: string | null = null;
    if (s.start !== null && s.due !== null && s.start > s.due) {
      shape = "invalid";
      warning = `Start after due: ${words(s.start)} is after ${words(s.due)}`;
      text = warning;
    } else if (s.start !== null && s.due !== null) {
      shape = "bar";
      left = x(s.start);
      width = (s.due + 1 - s.start) * ppd;
      text = "";
    } else if (s.due !== null) {
      shape = "dueOnly";
      left = x(s.due) + ppd / 2;
      text = "";
    } else if (s.start !== null) {
      shape = "startOnly";
      left = x(s.start);
      text = "";
    } else if (s.calculated !== null) {
      shape = "calculated";
      left = x(s.calculated[0]);
      width = (s.calculated[1] + 1 - s.calculated[0]) * ppd;
      text = `Calculated from children: ${words(s.calculated[0])} to ${words(s.calculated[1])}`;
    }
    const overdue = s.due !== null && s.due < day(TODAY) && !isDone(row.id);
    // An epic's share of done issues below it, as Rust works it out (rounded down).
    const below = sample(row.id)?.level === 1 && kept !== null ? kept.all.filter((other) => descends(other.id, row.id)) : [];
    const doneBelow = below.filter((other) => isDone(other.id)).length;
    const percent = below.length === 0 ? null : Math.floor((doneBelow * 100) / below.length);
    const dates = shape === "bar" ? `, start ${words(s.start!)}, due ${words(s.due!)}` : shape === "dueOnly" ? `, due ${words(s.due!)}` : shape === "startOnly" ? `, start ${words(s.start!)}` : shape === "calculated" ? ", calculated from children" : shape === "invalid" ? `, ${warning}` : ", no dates";
    return {
      row: at,
      id: row.id,
      key: row.key,
      title: row.title,
      level: row.level,
      indent: row.indent,
      levelText: row.levelText ?? null,
      statusName: row.statusName,
      statusKind: row.statusKind,
      shape,
      x: left,
      width,
      text,
      warning,
      treeWarning: row.warning ?? null,
      overdue,
      calculated: shape === "calculated",
      calculatedTip: shape === "calculated" ? "Calculated from the saved children. Old closed issues may not be saved, so it can be incomplete." : null,
      outside: false,
      outsideTip: null,
      overdueTip: overdue ? `Overdue: it was due on ${words(s.due!)} and is not done.` : null,
      outOfRange: null,
      dimmed: row.dimmed,
      selected: selected === row.id,
      canOpen: row.canOpen,
      open: row.open,
      countText: row.countText ?? null,
      countTip: row.countTip ?? null,
      progress: percent === null ? null : doneBelow / below.length,
      progressText: percent === null ? null : `${percent}%`,
      progressTip: percent === null ? null : `${percent}% done: ${doneBelow} of ${below.length} saved issues below this epic are done. Closed issues that are no longer saved are not counted.`,
      name: `${row.key} ${row.title}, level ${row.level}, ${row.statusName}${dates}${overdue ? ", overdue" : ""}${percent === null ? "" : `. ${percent}% done`}${row.canOpen ? (row.open ? ". Expanded." : ". Collapsed.") : ""}`,
    };
  }

  function frame(request: FrameRequest): TimelineFrame {
    calls.frame++;
    frames.push(request);
    if (!ok(request.prepared) || kept === null) return { stale: true, prepared: request.prepared } as TimelineFrame;
    const ppd = PPD[request.zoom] ?? 8;
    const rows = rowsFor(request.noDatesOnly);
    const first = Math.max(0, request.firstRow - 2);
    const last = Math.min(rows.length, request.firstRow + request.rowCount + 2);
    const position = clampPos(request.position, request.zoom, request.width);
    const offset = (position - RANGE_FIRST) * ppd;
    const from = Math.max(0, offset - request.pad - ppd);
    const to = Math.min(widthOf(request.zoom), offset + request.width + request.pad + ppd);
    const drawn = rows.slice(first, last).map((row, i) => rowOf(row, first + i, request.selected ?? null, ppd));
    const headings: TimelineFrame["headings"] = [];
    const weekends: TimelineFrame["weekends"] = [];
    const grid: number[] = [];
    for (let d = RANGE_FIRST; d <= RANGE_LAST; d++) {
      const date = dateOf(d);
      const x = (d - RANGE_FIRST) * ppd;
      if (request.zoom === "week" && [0, 6].includes(date.getUTCDay()) && x >= from - ppd && x <= to) weekends.push({ x, width: ppd });
      const starts = request.zoom === "week" ? date.getUTCDay() === 1 : request.zoom === "month" ? date.getUTCDate() === 1 : date.getUTCDate() === 1 && date.getUTCMonth() % 3 === 0;
      if (starts && x >= from - 200 && x <= to) {
        const widthDays = request.zoom === "week" ? 7 : request.zoom === "month" ? new Date(Date.UTC(date.getUTCFullYear(), date.getUTCMonth() + 1, 0)).getUTCDate() : 91;
        grid.push(x);
        headings.push({ x, width: widthDays * ppd, label: request.zoom === "week" ? words(d) : request.zoom === "month" ? (date.getUTCMonth() === 0 ? `Jan ${date.getUTCFullYear()}` : MONTHS[date.getUTCMonth()]!) : `Q${date.getUTCMonth() / 3 + 1} ${date.getUTCFullYear()}` });
      }
    }
    const lines: WireLine[] = [];
    const markers: WireMarker[] = [];
    const placed = new Map(drawn.map((row) => [row.id, row]));
    for (const [blockerId, target] of pairs()) {
      const s = sample(blockerId);
      const a = placed.get(blockerId);
      const b = placed.get(target);
      if (!request.showAllBlockers && request.selected !== blockerId && request.selected !== target) continue;
      const spanA = span(blockerId);
      const spanB = span(target);
      const conflict = s !== undefined && !isDone(blockerId) && spanA.due !== null && spanB.start !== null && spanB.start < spanA.due ? `${sample(target)?.key} starts on ${spanB.start}, before ${s.key} is due on ${spanA.due}` : null;
      if (s !== undefined && a !== undefined && b !== undefined && spanA.due !== null && spanB.start !== null) {
        lines.push({ fromRow: a.row, toRow: b.row, fromX: (spanA.due + 1 - RANGE_FIRST) * ppd, toX: (spanB.start - RANGE_FIRST) * ppd, fromKey: s.key, toKey: sample(target)!.key, text: `${s.key} blocks ${sample(target)!.key}`, conflict });
      } else if (a !== undefined || b !== undefined) {
        const here = (a ?? b)!;
        const other = a !== undefined ? sample(target) : s;
        const inOther = other?.project !== undefined && other.project !== kept.project;
        markers.push({ row: here.row, x: here.shape === "noDates" ? null : here.x, key: other?.key ?? "", reason: inOther ? "anotherProject" : "notInRows", text: inOther ? `${other?.key} is in another project` : `${other?.key ?? "an issue that is not saved"} is not in these rows`, conflict });
      }
    }
    return {
      stale: false,
      prepared: request.prepared,
      rows: drawn,
      firstRow: first,
      rowCount: last - first,
      totalRows: rows.length,
      headings,
      grid,
      weekends,
      todayX: (day(TODAY) - RANGE_FIRST) * ppd + ppd / 2,
      contentWidth: widthOf(request.zoom),
      offset,
      position,
      zoom: request.zoom,
      coversFrom: from,
      coversTo: to,
      selectedRow: drawn.find((r) => r.id === request.selected)?.row ?? null,
      lines,
      markers,
      leftOut: 0,
      leftOutText: null,
    };
  }

  function move(request: MoveRequest): Moved {
    calls.move++;
    if (!ok(request.prepared)) return { stale: true, zoom: request.zoom, position: request.position, offset: 0, moved: false };
    const ppd = PPD[request.zoom] ?? 8;
    const daysWide = request.width / ppd;
    let zoom = request.zoom;
    let position = request.position;
    let moved = true;
    switch (request.kind) {
      case "pan":
        position += Math.sign(request.amount) * 0.8 * daysWide;
        break;
      case "points":
        position += request.amount / ppd;
        break;
      case "today":
      case "start":
        position = day(TODAY) + 0.5 - daysWide / 2;
        break;
      case "toSelected": {
        const s = request.selected === null || request.selected === undefined ? null : span(request.selected);
        const begin = s?.start ?? s?.due ?? s?.calculated?.[0];
        if (begin === undefined || begin === null) moved = false;
        else position = begin - 2;
        break;
      }
      case "zoomIn":
      case "zoomOut": {
        const order = ["week", "month", "quarter"];
        const next = order[Math.min(2, Math.max(0, order.indexOf(zoom) + (request.kind === "zoomIn" ? -1 : 1)))]!;
        const middle = position + daysWide / 2;
        zoom = next;
        position = middle - request.width / (PPD[next] ?? 8) / 2;
        break;
      }
      case "clamp":
        break;
    }
    const clamped = clampPos(position, zoom, request.width);
    return { stale: false, zoom, position: clamped, offset: (clamped - RANGE_FIRST) * (PPD[zoom] ?? 8), moved };
  }

  function step(request: StepRequest): StepResult {
    calls.step++;
    if (!ok(request.prepared) || kept === null) return { stale: true, select: null, toggle: null, row: null };
    const rows = rowsFor(request.noDatesOnly);
    const at = rows.findIndex((r) => r.id === request.selected);
    const here = rows[at];
    const to = (index: number): StepResult => ({ stale: false, select: rows[index]?.id ?? null, toggle: null, row: rows[index] === undefined ? null : index });
    const nothing: StepResult = { stale: false, select: null, toggle: null, row: at < 0 ? null : at };
    switch (request.kind) {
      case "next":
        return rows.length === 0 ? nothing : to(Math.min(rows.length - 1, at < 0 ? 0 : at + 1));
      case "previous":
        return rows.length === 0 ? nothing : to(Math.max(0, at < 0 ? 0 : at - 1));
      case "toggle":
        return here?.canOpen === true ? { ...nothing, toggle: { id: here.id, open: !here.open } } : nothing;
      case "right":
        if (here?.canOpen !== true) return nothing;
        return !here.open ? { ...nothing, toggle: { id: here.id, open: true } } : to(rows.findIndex((r) => r.id === here.firstChild));
      case "left":
        if (here === undefined) return nothing;
        if (here.canOpen && here.open) return { ...nothing, toggle: { id: here.id, open: false } };
        return to(rows.findIndex((r) => r.id === here.parentRow));
      case "locate":
        return nothing;
    }
  }

  function details(request: DetailsRequest): TimelineDetails | null {
    if (!ok(request.prepared) || kept === null) return null;
    const row = kept.all.find((r) => r.id === request.id);
    if (row === undefined) return null;
    const s = span(row.id);
    const dates = s.start !== null && s.due !== null ? `Start ${words(s.start)}, due ${words(s.due)}` : s.due !== null ? `Due ${words(s.due)}` : s.start !== null ? `Start ${words(s.start)}` : s.calculated !== null ? `Calculated from children: ${words(s.calculated[0])} to ${words(s.calculated[1])}` : "No dates";
    const warnings: string[] = [];
    if (s.start !== null && s.due !== null && s.start > s.due) warnings.push(`Start after due: ${words(s.start)} is after ${words(s.due)}`);
    if (s.due !== null && s.due < day(TODAY) && !isDone(row.id)) warnings.push(`Overdue: it was due on ${words(s.due)} and is not done.`);
    const conflicts: string[] = [];
    for (const [blockerId, target] of pairs()) {
      if (target !== row.id && blockerId !== row.id) continue;
      const blocker = sample(blockerId);
      const a = span(blockerId);
      const b = span(target);
      if (blocker !== undefined && !isDone(blockerId) && a.due !== null && b.start !== null && b.start < a.due) conflicts.push(`${sample(target)?.key} starts on ${b.start}, before ${blocker.key} is due on ${a.due}`);
    }
    return { row, dates, warnings, conflicts };
  }

  return {
    prepare: async (query: TimelineQuery) => {
      calls.prepare++;
      const hold = source.hold?.();
      if (hold !== null && hold !== undefined) await hold;
      if (source.fail?.() === true) throw new Error("The saved issues could not be read. Try again.");
      // Rust reads off the engine thread and replaces the prepared data when it is done (library.rs `prepare_timeline`): until then the old
      // data still answers `timelineStep` and the others, so a call right after the ask is not `stale`.
      await Promise.resolve();
      return prepare(query);
    },
    frame,
    move,
    step,
    details,
    calls,
    frames,
  };
}
