// A stand-in for the find and Jira search calls of a `Session`, for tests and for the screenshot app. It
// answers from made-up samples, records what was asked, and lets a test hold, fail or script every call. It
// never touches the network, a file, a token or a database. It follows Rust's rules (`finder.rs`) only as far
// as the TSX tests need.

import type { FindRead, FoundRow, JiraRead, JiraRow } from "jira";

import type { Sample } from "../issues/sample-data";
import type { FindSession } from "./find-state";

const KIND = { new: "todo", indeterminate: "progress", done: "done" } as const;

/** The rows that Rust shows at most. */
export const FIND_LIMIT = 50;

/** One made-up row of the saved issues. */
export function foundRow(sample: Sample, samples: readonly Sample[]): FoundRow {
  const parent = samples.find((one) => one.id === sample.parent)?.key ?? null;
  const project = sample.project === "1" ? "APP" : "OPS";
  const meta = [sample.status, project, ...(parent === null ? [] : [`Parent ${parent}`])].join(" · ");
  return {
    id: sample.id,
    key: sample.key,
    title: sample.title,
    statusKind: KIND[sample.category],
    statusName: sample.status,
    projectKey: project,
    parentKey: parent,
    meta,
    name: `${sample.key}, ${sample.title}. Status: ${sample.status}.${parent === null ? "" : ` Parent: ${parent}.`} Project: ${project}.`,
  };
}

/** The answer of the saved issues to `text`, for the samples (normal issues only). */
export function sampleFind(text: string, samples: readonly Sample[], revision: number, limit = FIND_LIMIT): FindRead {
  const wanted = text.trim();
  const low = wanted.toLowerCase();
  const normal = samples.filter((sample) => !sample.context);
  const found = normal.filter((sample) => (low === "" ? sample.category !== "done" : sample.key.toLowerCase().includes(low) || sample.title.toLowerCase().includes(low)));
  const rows = found.slice(0, limit).map((sample) => foundRow(sample, samples));
  const noSaved = normal.length === 0;
  return {
    revision,
    text: wanted,
    heading: wanted === "" ? "Open issues" : "Saved issues",
    rows,
    total: found.length,
    cutText: found.length > rows.length ? `Showing ${rows.length} of ${found.length}. ${found.length - rows.length} not shown.` : null,
    emptyText: noSaved ? "No issues are saved yet. They appear after the first sync." : found.length === 0 ? (wanted === "" ? "No open issues." : `No issues match "${wanted}".`) : null,
    noSaved,
    jiraText: wanted === "" ? null : `Search Jira for "${wanted}"`,
  };
}

/** One made-up result from Jira. */
export function jiraRow(id: string, extra: Partial<JiraRow> = {}): JiraRow {
  const saved = extra.saved ?? false;
  const source = saved ? "From Jira, saved here." : "From Jira, not saved here.";
  const key = extra.key ?? `ZED-${id}`;
  const title = extra.title ?? `Result ${id} from Jira`;
  return {
    id,
    key,
    title,
    statusKind: "todo",
    statusName: "To Do",
    projectKey: "ZED",
    parentKey: null,
    meta: "To Do · ZED",
    saved,
    sourceText: source,
    name: `${key}, ${title}. Status: To Do. ${source}`,
    ...extra,
  };
}

/** One made-up answer of a Jira search. `more` and the counts follow the rows. */
export function jiraRead(number: number, rows: readonly JiraRow[], extra: Partial<JiraRead> = {}): JiraRead {
  return {
    number,
    outcome: "loaded",
    text: null,
    rows: [...rows],
    loaded: rows.length,
    loadedText: rows.length === 0 ? null : `${rows.length} loaded from Jira`,
    more: false,
    moreText: null,
    ...extra,
  };
}

export interface FindStandInOptions {
  samples: () => readonly Sample[];
  revision: () => number;
  /** Called at the start of each `find`: a promise that a test holds, or `null`. It gets the text. */
  hold?: (text: string) => Promise<void> | null;
  /** Makes `find` reject while it returns true. */
  fail?: () => boolean;
  /** How many rows `find` shows at most. */
  limit?: number;
}

/** What a test scripts for Jira. Each may return a promise that the test holds. */
export interface JiraScript {
  start?: (text: string) => JiraRead | Promise<JiraRead>;
  more?: (number: number) => JiraRead | Promise<JiraRead>;
  recheck?: (number: number) => JiraRead | Promise<JiraRead>;
}

/** The stand-in members and what a test reads or sets. */
export function createFindStandIn(options: FindStandInOptions) {
  const calls = { finds: [] as string[], starts: [] as string[], mores: [] as number[], rechecks: [] as number[], cancels: 0 };
  const script: JiraScript = {};
  let numbers = 0;
  const session: FindSession = {
    async find(query) {
      calls.finds.push(query.text);
      const held = options.hold?.(query.text);
      if (held !== null && held !== undefined) await held;
      if (options.fail?.() === true) throw new Error("The saved issues cannot be read now.");
      return sampleFind(query.text, options.samples(), options.revision(), options.limit);
    },
    async startJiraSearch(text) {
      calls.starts.push(text);
      const number = ++numbers;
      return script.start === undefined ? jiraRead(number, []) : await script.start(text);
    },
    async moreJiraSearch(number) {
      calls.mores.push(number);
      return script.more === undefined ? jiraRead(number, []) : await script.more(number);
    },
    async recheckJiraSearch(number) {
      calls.rechecks.push(number);
      return script.recheck === undefined ? jiraRead(number, []) : await script.recheck(number);
    },
    cancelJiraSearch() {
      calls.cancels++;
      return Promise.resolve();
    },
  };
  return { session, calls, script };
}
