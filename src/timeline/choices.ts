// What the timeline remembers in NSH `Storage`, for each project: the zoom, the position as a DATE (a
// day number with a fraction, not points), the width of the name column, the closed rows, whether all
// blocker lines show, the filters and "only issues without dates". Also the last project. Only IDs
// and choices are saved, never issue text. Every value that is read is checked: a missing, old or bad
// value gives the default, and the sizes are limited.
//
// Keys: `gantt.project` and, for each project ID, `gantt.view.<ID>` (one JSON object with the plain
// choices), `gantt.closed.<ID>` and `gantt.filters.<ID>` (the same text as the list's, `issues/choices.ts`).

import { Storage } from "nsh";
import type { Filters } from "jira";

import { closedText, filtersText, forTimeline, NO_FILTERS, parseClosed, parseFilters } from "../issues/choices";

/** The zoom levels, as Rust names them. */
export const ZOOMS = ["week", "month", "quarter"] as const;
export type ZoomName = (typeof ZOOMS)[number];

/** The width of the name column, in points: where it starts, and its limits. */
export const NAME_W = 320;
export const NAME_MIN = 200;
export const NAME_MAX = 800;
/** The date lane keeps at least this much room, so the names cannot take the whole window. */
export const DATES_MIN = 240;
/** How far one step of "wider" or "narrower" moves the name column. */
export const NAME_STEP = 40;

/** A day number from 0001-01-01 to 9999-12-31 (1970-01-01 is 0). */
const MIN_DAY = -719_162;
const MAX_DAY = 2_932_896;
const MAX_PROJECTS = 100;
const PROJECT = "gantt.project";
const VIEW = "gantt.view.";
const CLOSED = "gantt.closed.";
const FILTERS = "gantt.filters.";

/** The choices of one project that are not the rows or the filters. */
export interface ViewChoices {
  zoom: ZoomName;
  /** The date at the left edge: a day number with a fraction. `null` until the first time: Rust shows today. */
  position: number | null;
  names: number;
  blockers: boolean;
  noDates: boolean;
}

/** Everything saved for one project. */
export interface ProjectChoices extends ViewChoices {
  closed: string[];
  filters: Filters;
}

export const DEFAULT_VIEW: ViewChoices = { zoom: "month", position: null, names: NAME_W, blockers: false, noDates: false };

/** A project ID that can be saved. Rust checks that the project exists. */
export function parseProject(value: unknown): string | null {
  return typeof value === "string" && /^[A-Za-z0-9_-]{1,40}$/.test(value) ? value : null;
}

export function parseZoom(value: unknown): ZoomName {
  return ZOOMS.includes(value as ZoomName) ? (value as ZoomName) : "month";
}

/** A name width inside the limits, or the default. */
export function parseNames(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) ? Math.round(Math.min(NAME_MAX, Math.max(NAME_MIN, value))) : NAME_W;
}

/** A saved position, or `null` for none or a bad one. */
export function parsePosition(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) && value >= MIN_DAY && value <= MAX_DAY ? value : null;
}

/** The saved choices of one project: JSON text of a plain object. Anything else is the default. */
export function parseView(value: unknown): ViewChoices {
  if (typeof value !== "string" || value.length > 500) return DEFAULT_VIEW;
  try {
    const data: unknown = JSON.parse(value);
    if (typeof data !== "object" || data === null || Array.isArray(data)) return DEFAULT_VIEW;
    const record = data as Record<string, unknown>;
    return {
      zoom: parseZoom(record["zoom"]),
      position: parsePosition(record["position"]),
      names: parseNames(record["names"]),
      blockers: record["blockers"] === true,
      noDates: record["noDates"] === true,
    };
  } catch {
    return DEFAULT_VIEW;
  }
}

/** The text to save for the choices of one project. */
export function viewText(choices: ViewChoices): string {
  return JSON.stringify({ zoom: choices.zoom, position: choices.position, names: parseNames(choices.names), blockers: choices.blockers, noDates: choices.noDates });
}

/** What is saved at start. */
export interface Saved {
  project: string | null;
  projects: Record<string, ProjectChoices>;
}

/** Reads everything that is saved. A failed read gives the defaults. It never rejects. */
export async function loadSaved(): Promise<Saved> {
  const saved: Saved = { project: null, projects: {} };
  try {
    saved.project = parseProject(await Storage.getItem(PROJECT));
    const keys = (await Storage.keys()).slice(0, MAX_PROJECTS * 4);
    const entry = (id: string): ProjectChoices => (saved.projects[id] ??= { ...DEFAULT_VIEW, closed: [], filters: NO_FILTERS });
    for (const key of keys) {
      for (const [prefix, apply] of [
        [VIEW, (id: string, text: unknown) => Object.assign(entry(id), parseView(text))],
        [CLOSED, (id: string, text: unknown) => Object.assign(entry(id), { closed: parseClosed(text) })],
        [FILTERS, (id: string, text: unknown) => Object.assign(entry(id), { filters: forTimeline(parseFilters(text)) })],
      ] as const) {
        if (!key.startsWith(prefix)) continue;
        const id = parseProject(key.slice(prefix.length));
        if (id !== null && (saved.projects[id] !== undefined || Object.keys(saved.projects).length < MAX_PROJECTS)) apply(id, await Storage.getItem(key));
      }
    }
  } catch (error) {
    console.error(`proji: could not read the saved timeline choices, so the defaults apply: ${error}`);
  }
  return saved;
}

function save(key: string, value: string) {
  // The choice applies until the app closes even if saving fails.
  Storage.setItem(key, value).catch((error: unknown) => {
    console.error(`proji: could not save a timeline choice, so it will not survive a restart: ${error}`);
  });
}

export function saveProject(id: string) {
  save(PROJECT, id);
}
export function saveView(id: string, choices: ViewChoices) {
  save(VIEW + id, viewText(choices));
}
export function saveClosed(id: string, ids: readonly string[]) {
  save(CLOSED + id, closedText(ids));
}
export function saveFilters(id: string, filters: Filters) {
  save(FILTERS + id, filtersText(filters));
}
