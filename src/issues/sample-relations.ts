// Made-up relationships for tests and screenshots, shaped like Rust's `RelationsView`. In the app Rust makes every
// one of these values, with every text (`ext/jira/src/relations.rs`, with Rust tests). This follows
// the same sections, order and states only as far as the TSX tests need. All names are made up.

import type { RelEntry, RelRow, RelationsRead, RelationsView } from "jira";

import type { Sample } from "./sample-data";

const kindOf = (category: string) => (category === "new" ? "todo" : category === "indeterminate" ? "progress" : category === "done" ? "done" : "unknown");
const OUTSIDE = "This issue is not in the list you are looking at. Change the view or the filters to see it there.";
const UNSAVED = "an issue that is not saved";

const entry = (entryId: string, sample: Sample | undefined, id: string, extra: Partial<RelEntry> = {}): RelEntry => {
  const key = sample?.key ?? UNSAVED;
  const title = sample?.title ?? "Title not known";
  const statusName = sample?.status ?? "Status not known";
  const notSavedText = sample === undefined ? "Not saved here. Only its ID is known." : null;
  const note = sample?.context === true ? "Saved only as a parent." : null;
  const pieces = [`${key}, ${title}. Status: ${statusName}.`, extra.stateText ? `${extra.stateText}.` : "", notSavedText ?? "", note ?? ""].filter((x) => x !== "");
  return {
    id,
    entryId,
    key,
    openKey: sample?.key ?? null,
    title,
    statusKind: sample === undefined ? "unknown" : kindOf(sample.category),
    statusName,
    stateText: null,
    saved: sample !== undefined,
    notSavedText,
    linkDataText: null,
    countText: null,
    countTip: null,
    note,
    name: pieces.join(" "),
    ...extra,
  };
};

const section = (id: string, text: string, extra: Partial<RelRow> = {}): RelRow => ({ id: `section:${id}`, kind: "section", text, summary: null, countText: null, countTip: null, note: null, entry: null, ...extra });
const row = (e: RelEntry): RelRow => ({ id: e.entryId, kind: "entry", text: "", entry: e });

/** What `Session.readRelations` answers for one issue, made from the samples. */
export function sampleRelations(issueId: string, samples: readonly Sample[], revision = 1): RelationsRead {
  const byId = new Map(samples.map((s) => [s.id, s]));
  const me = byId.get(issueId);
  const rows: RelRow[] = [];

  // Parents, the root first. A parent that is not available ends the path.
  const path: { id: string; unavailable: boolean }[] = [];
  const seen = new Set([issueId]);
  for (let at = me; at?.parent !== undefined && !seen.has(at.parent); ) {
    seen.add(at.parent);
    const parent = byId.get(at.parent);
    path.push({ id: at.parent, unavailable: at.orphan === true });
    at = at.orphan === true ? undefined : parent;
  }
  if (path.length > 0) {
    rows.push(section("parents", "Parents", { summary: [...path].reverse().map((p) => byId.get(p.id)?.key ?? UNSAVED).join(" > ") }));
    for (const p of [...path].reverse()) {
      const e = entry(`parents:${p.id}`, p.unavailable ? undefined : byId.get(p.id), p.id);
      rows.push(row(p.unavailable ? { ...e, key: "Parent not available", note: "Jira says that this parent is not available to this account." } : e));
    }
  }

  // Children, oldest first, with the done count of the list.
  const kids = samples.filter((s) => s.parent === issueId && s.orphan !== true).sort((a, b) => a.day - b.day);
  if (kids.length > 0) {
    const counted = kids.filter((k) => k.context !== true);
    const done = counted.filter((k) => k.category === "done").length;
    rows.push(section("children", "Children", { countText: `${done}/${counted.length}`, countTip: "Counts only the child issues that are saved. Old closed children may not be." }));
    for (const k of kids) {
      const below = samples.filter((s) => s.parent === k.id && s.context !== true);
      const below_done = below.filter((s) => s.category === "done").length;
      rows.push(row(entry(`children:${k.id}`, k, k.id, below.length > 0 ? { countText: `${below_done}/${below.length}`, countTip: "Counts only the child issues that are saved. Old closed children may not be." } : {})));
    }
  }

  // Blockers: open first, then unknown, then done. An issue that is not saved is unknown.
  const rank = (s: Sample | undefined) => (s === undefined ? 1 : s.category === "done" ? 2 : 0);
  const stateText = (s: Sample | undefined) => (s === undefined ? "Not known whether it is done" : s.category === "done" ? "Done" : "Open");
  const ordered = (ids: string[]) => [...ids].sort((a, b) => rank(byId.get(a)) - rank(byId.get(b)) || (byId.get(a)?.key ?? "~").localeCompare(byId.get(b)?.key ?? "~", undefined, { numeric: true }));
  const blockers = ordered(me?.blockedBy ?? []);
  if (blockers.length > 0) {
    const open = blockers.filter((id) => rank(byId.get(id)) === 0).length;
    rows.push(section("blocked-by", "Blocked by", { summary: open > 0 ? (open === 1 ? "1 open blocker" : `${open} open blockers`) : "It is not known whether all blockers are done" }));
    for (const id of blockers) rows.push(row(entry(`blocked-by:${id}`, byId.get(id), id, { stateText: stateText(byId.get(id)) })));
  }
  const blocks = ordered(samples.filter((s) => s.blockedBy?.includes(issueId)).map((s) => s.id));
  if (blocks.length > 0) {
    rows.push(section("blocks", "Blocks", { summary: `Blocks ${blocks.length === 1 ? "1 issue" : `${blocks.length} issues`}` }));
    for (const id of blocks) rows.push(row(entry(`blocks:${id}`, byId.get(id), id, { stateText: stateText(byId.get(id)) })));
  }

  // Other links, grouped by the name of their direction.
  const related = me?.related ?? [];
  if (related.length > 0) {
    rows.push(section("links", "Other links"));
    for (const name of [...new Set(related.map((r) => r.name))].sort()) {
      rows.push({ id: `group:links:${name}`, kind: "group", text: name, entry: null });
      for (const r of related.filter((x) => x.name === name)) rows.push(row(entry(`link:${issueId}>${r.id}`, byId.get(r.id), r.id)));
    }
  }

  const first = rows.find((r) => r.id === "section:children") === undefined ? null : kids[0]?.id;
  const firstOpen = blockers.find((id) => rank(byId.get(id)) === 0);
  const view: RelationsView = {
    issueId,
    revision,
    subject: entry("subject", me, issueId),
    rows,
    parentId: path[0]?.id ?? null,
    ancestorIds: path.map((p) => p.id),
    firstChildId: first ?? null,
    firstOpenBlockerId: firstOpen ?? null,
    outsideText: OUTSIDE,
  };
  return { issueId, relations: view, text: null };
}
