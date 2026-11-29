// The stand-in for Rust's blocker markers (story 4.5). Test support: the real rules are in
// `ext/jira/src/blockers.rs` and `ext/jira/src/views/blocks.rs`, with Rust tests. This follows them
// only as far as the TSX tests need, with the same words. All data is made up.

import type { Marker } from "jira";

import type { Sample } from "./sample-data";

/** The markers of one made-up issue. */
export interface Marks {
  blocked: Marker | null;
  unknown: Marker | null;
  blocking: Marker | null;
}

const NONE: Marks = { blocked: null, unknown: null, blocking: null };
const UNSAVED = "an issue that is not saved";

const number = (key: string) => Number(key.slice(key.lastIndexOf("-") + 1));
const project = (key: string) => key.slice(0, key.lastIndexOf("-"));
/** The order of Rust's lists: by project, then by number. */
const byKey = (a: Sample, b: Sample) => project(a.key).localeCompare(project(b.key)) || number(a.key) - number(b.key);

/** Up to five keys, then how many more (`APP-1 and APP-2`, `APP-1, APP-2 and 3 more`). */
function names(keys: readonly string[]): string {
  const shown = keys.slice(0, 5);
  const rest = keys.length - shown.length;
  const head = shown.length > 1 && rest === 0 ? `${shown.slice(0, -1).join(", ")} and ${shown[shown.length - 1]}` : shown.join(", ");
  return rest > 0 ? `${head} and ${rest} more` : head;
}

/** The markers of every sample, by ID. `blockedBy` lists the IDs of the blockers. An ID that is not a
 * sample is a blocker whose state is not known. */
export function marksFor(samples: readonly Sample[]): Map<string, Marks> {
  const byId = new Map(samples.map((s) => [s.id, s]));
  const out = new Map<string, Marks>();
  for (const s of samples) {
    const blockers = [...new Set(s.blockedBy ?? [])];
    const open = blockers.map((id) => byId.get(id)).filter((b): b is Sample => b !== undefined && b.category !== "done").sort(byKey);
    const unknown = blockers.filter((id) => !byId.has(id));
    const blocks = samples.filter((t) => (t.blockedBy ?? []).includes(s.id) && t.category !== "done");
    const done = s.category === "done";
    out.set(s.id, {
      blocked: done || open.length === 0 ? null : { label: String(open.length), tip: `${open.length === 1 ? "1 open blocker" : `${open.length} open blockers`}. Blocked by ${names(open.map((b) => b.key))}` },
      unknown: done || open.length > 0 || unknown.length === 0 ? null : { label: "", tip: unknown.length === 1 ? `It is not known whether ${UNSAVED} is done` : `It is not known whether ${names(unknown.map(() => UNSAVED))} are done` },
      blocking: done || blocks.length === 0 ? null : { label: String(blocks.length), tip: `Blocks ${names(blocks.sort(byKey).map((b) => b.key))}` },
    });
  }
  return out;
}

/** The markers of one sample. */
export const marksOf = (marks: Map<string, Marks>, sample: Sample): Marks => marks.get(sample.id) ?? NONE;

/** The blocked or unknown issues below a closed parent, and Rust's words for them. */
export function belowMarker(blocked: number, unknown: number): Marker | null {
  const parts: string[] = [];
  if (blocked > 0) parts.push(blocked === 1 ? "1 issue below is blocked" : `${blocked} issues below are blocked`);
  if (unknown > 0) parts.push(unknown === 1 ? "1 issue below is unknown" : `${unknown} issues below are unknown`);
  return parts.length === 0 ? null : { label: `${blocked + unknown} below`, tip: parts.join(", ") };
}
