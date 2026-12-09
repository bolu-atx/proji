// What Planning and Sprint remember in NSH `Storage`: the project, the board of each project, and for each board the
// closed groups, the filters of each view and the chosen sprint. Only IDs and choices are saved, never issue text, a name,
// an email or a token. Every value that is read is checked: a missing, old or bad value gives the default, and a
// choice that points at something that is gone (a board, a sprint, a group) is dropped by Rust's answer, never breaks a view.
//
// Keys: `boards.project`, `boards.board.<project key>`, `planning.closed.<board>`, `planning.filters.<board>`,
// `sprint.filters.<board>`, `sprint.pick.<board>`, `planning.person.<board>` and `sprint.person.<board>` (grouped by person), `sprint.lane.<board>` (the width of the lanes), `planning.hide.<board>` (the completed work that is hidden), and `planning.fields.<board>`, `sprint.fields.<board>` (`fields/fields.ts`).

import { Storage } from "nsh";
import type { Filters } from "jira";

import { DEFAULT_SHOWN, fieldsKey, parseShown, type Shown } from "../fields/fields";
import { LANE_MAX, LANE_MIN, LANE_W } from "./sizes";
import { closedText, filtersText, NO_FILTERS, parseClosed, parseFilters } from "../issues/choices";

const PROJECT = "boards.project";
const BOARD = "boards.board.";
const CLOSED = "planning.closed.";
const PLAN_FILTERS = "planning.filters.";
const SPRINT_FILTERS = "sprint.filters.";
const PICK = "sprint.pick.";
const PERSON = "planning.person.";
const SPRINT_PERSON = "sprint.person.";
const HIDE = "planning.hide.";
const LANE = "sprint.lane.";
const MAX_KEYS = 900;

/** The filters these views offer: epic, label and assignee. Another type never filters here. */
export const forBoard = (filters: Filters): Filters => ({ ...NO_FILTERS, epics: filters.epics, labels: filters.labels, assignees: filters.assignees });

/** The sprint that was chosen, and the last active one that was chosen. */
export interface SprintPick {
  current: number | null;
  lastActive: number | null;
}
export const NO_PICK: SprintPick = { current: null, lastActive: null };

/** A project key that can be saved. Rust checks that the project exists. */
export function parseProject(value: unknown): string | null {
  return typeof value === "string" && /^[A-Za-z0-9_-]{1,40}$/.test(value) ? value : null;
}

/** A board ID that can be saved. Rust checks that the board exists. */
export function parseBoardId(value: unknown): number | null {
  if (typeof value !== "string" || !/^[0-9]{1,9}$/.test(value)) return null;
  const id = Number(value);
  return id > 0 ? id : null;
}

function parseSprintId(value: unknown): number | null {
  return typeof value === "number" && Number.isInteger(value) && value > 0 && value <= 0xffff_ffff ? value : null;
}

/** The saved sprint choice: JSON text of a plain object. Anything else is no choice. */
export function parsePick(value: unknown): SprintPick {
  if (typeof value !== "string" || value.length > 100) return NO_PICK;
  try {
    const data: unknown = JSON.parse(value);
    if (typeof data !== "object" || data === null || Array.isArray(data)) return NO_PICK;
    const record = data as Record<string, unknown>;
    return { current: parseSprintId(record["current"]), lastActive: parseSprintId(record["lastActive"]) };
  } catch {
    return NO_PICK;
  }
}

export const pickText = (pick: SprintPick): string => JSON.stringify({ current: pick.current, lastActive: pick.lastActive });

/** The completed work that Planning hides (story 7.8). */
export interface Hide {
  issues: boolean;
  epics: boolean;
}
export const NO_HIDE: Hide = { issues: false, epics: false };

/** The saved choice: `issues`, `epics` or `issues,epics`. Anything else hides nothing. */
export function parseHide(value: unknown): Hide {
  if (value !== "issues" && value !== "epics" && value !== "issues,epics") return NO_HIDE;
  return { issues: value !== "epics", epics: value !== "issues" };
}

export const hideText = (hide: Hide): string => [hide.issues ? "issues" : "", hide.epics ? "epics" : ""].filter((part) => part !== "").join(",");

/** A lane width inside the limits, as saved text. A missing, old or bad value gives the default. */
export function parseLaneWidth(value: unknown): number {
  if (typeof value !== "string" || !/^[0-9]{1,5}$/.test(value)) return LANE_W;
  return Math.min(LANE_MAX, Math.max(LANE_MIN, Number(value)));
}

/** Everything saved for one board. */
export interface BoardChoices {
  closed: string[];
  planningFilters: Filters;
  sprintFilters: Filters;
  pick: SprintPick;
  /** Planning is grouped by person. */
  byPerson: boolean;
  /** Sprint is grouped by person. */
  sprintByPerson: boolean;
  hide: Hide;
  /** The width of every Sprint lane. */
  laneWidth: number;
  planningFields: Shown;
  sprintFields: Shown;
}

export const defaults = (): BoardChoices => ({ closed: [], planningFilters: NO_FILTERS, sprintFilters: NO_FILTERS, pick: NO_PICK, byPerson: false, sprintByPerson: false, hide: NO_HIDE, laneWidth: LANE_W, planningFields: DEFAULT_SHOWN.planning, sprintFields: DEFAULT_SHOWN.sprint });

export interface Saved {
  project: string | null;
  boards: Record<string, number>;
  byBoard: Record<number, BoardChoices>;
}

/** Reads everything that is saved. A failed read gives the defaults. It never rejects. */
export async function loadSaved(): Promise<Saved> {
  const saved: Saved = { project: null, boards: {}, byBoard: {} };
  try {
    saved.project = parseProject(await Storage.getItem(PROJECT));
    const keys = (await Storage.keys()).slice(0, MAX_KEYS);
    const entry = (id: number): BoardChoices => (saved.byBoard[id] ??= defaults());
    for (const key of keys) {
      if (key.startsWith(BOARD)) {
        const project = parseProject(key.slice(BOARD.length));
        const board = parseBoardId(await Storage.getItem(key));
        if (project !== null && board !== null) saved.boards[project] = board;
        continue;
      }
      for (const [prefix, apply] of [
        [CLOSED, (id: number, text: unknown) => Object.assign(entry(id), { closed: parseClosed(text) })],
        [PLAN_FILTERS, (id: number, text: unknown) => Object.assign(entry(id), { planningFilters: forBoard(parseFilters(text)) })],
        [SPRINT_FILTERS, (id: number, text: unknown) => Object.assign(entry(id), { sprintFilters: forBoard(parseFilters(text)) })],
        [PICK, (id: number, text: unknown) => Object.assign(entry(id), { pick: parsePick(text) })],
        [PERSON, (id: number, text: unknown) => Object.assign(entry(id), { byPerson: text === "on" })],
        [SPRINT_PERSON, (id: number, text: unknown) => Object.assign(entry(id), { sprintByPerson: text === "on" })],
        [HIDE, (id: number, text: unknown) => Object.assign(entry(id), { hide: parseHide(text) })],
        [LANE, (id: number, text: unknown) => Object.assign(entry(id), { laneWidth: parseLaneWidth(text) })],
        [fieldsKey("planning", ""), (id: number, text: unknown) => Object.assign(entry(id), { planningFields: parseShown(text, "planning") })],
        [fieldsKey("sprint", ""), (id: number, text: unknown) => Object.assign(entry(id), { sprintFields: parseShown(text, "sprint") })],
      ] as const) {
        if (!key.startsWith(prefix)) continue;
        const id = parseBoardId(key.slice(prefix.length));
        if (id !== null) apply(id, await Storage.getItem(key));
      }
    }
  } catch (error) {
    console.error(`proji: could not read the saved board choices, so the defaults apply: ${error}`);
  }
  return saved;
}

function save(key: string, value: string) {
  // The choice applies until the app closes even if saving fails.
  Storage.setItem(key, value).catch((error: unknown) => {
    console.error(`proji: could not save a board choice, so it will not survive a restart: ${error}`);
  });
}

export const saveProject = (key: string) => save(PROJECT, key);
export const saveBoard = (project: string, board: number) => save(BOARD + project, String(board));
export const saveClosed = (board: number, ids: readonly string[]) => save(CLOSED + board, closedText(ids));
export const savePlanningFilters = (board: number, filters: Filters) => save(PLAN_FILTERS + board, filtersText(filters));
export const saveSprintFilters = (board: number, filters: Filters) => save(SPRINT_FILTERS + board, filtersText(filters));
export const savePick = (board: number, pick: SprintPick) => save(PICK + board, pickText(pick));
export const saveByPerson = (board: number, on: boolean) => save(PERSON + board, on ? "on" : "off");
export const saveSprintByPerson = (board: number, on: boolean) => save(SPRINT_PERSON + board, on ? "on" : "off");
export const saveLaneWidth = (board: number, width: number) => save(LANE + board, String(Math.round(width)));
export const saveHide = (board: number, hide: Hide) => save(HIDE + board, hideText(hide));
