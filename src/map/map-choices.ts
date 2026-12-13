// What the relation map remembers in NSH `Storage` (story 10.1): the scope and the switches of the links and of
// closed issues (`map.view`, one JSON object), and the label and epic filters (`map.filters`, the same text as the
// list's, `issues/choices.ts`). Only choices are saved, never issue text. A missing, old or bad value gives the default.
// The layout values (story 10.2, `map.layout`) are Rust's text: Rust writes it, reads it back and checks it.
// Pins are not saved: they last for the session only.

import { Storage } from "nsh";
import type { Filters } from "jira";

import { filtersText, forTimeline, NO_FILTERS, parseFilters } from "../issues/choices";

const VIEW = "map.view";
const FILTERS = "map.filters";
const LAYOUT = "map.layout";

/** The scope and the switches. */
export interface MapChoices {
  /** The connected group of the selected issue, or the whole project. */
  scope: "group" | "project";
  /** Show every closed issue in scope, not only the ones that block open work. */
  closed: boolean;
  blocks: boolean;
  parents: boolean;
  others: boolean;
}

export const DEFAULT_CHOICES: MapChoices = { scope: "group", closed: false, blocks: true, parents: true, others: true };

/** The saved switches: JSON text of a plain object. Anything else is the default. */
export function parseChoices(value: unknown): MapChoices {
  if (typeof value !== "string" || value.length > 300) return DEFAULT_CHOICES;
  try {
    const data: unknown = JSON.parse(value);
    if (typeof data !== "object" || data === null || Array.isArray(data)) return DEFAULT_CHOICES;
    const record = data as Record<string, unknown>;
    const flag = (key: keyof MapChoices, fallback: boolean) => (typeof record[key] === "boolean" ? (record[key] as boolean) : fallback);
    return {
      scope: record["scope"] === "project" ? "project" : "group",
      closed: flag("closed", false),
      blocks: flag("blocks", true),
      parents: flag("parents", true),
      others: flag("others", true),
    };
  } catch {
    return DEFAULT_CHOICES;
  }
}

export function choicesText(choices: MapChoices): string {
  const { scope, closed, blocks, parents, others } = choices;
  return JSON.stringify({ scope, closed, blocks, parents, others });
}

/** Reads what is saved. A failed read gives the defaults. It never rejects. */
export async function loadMapChoices(): Promise<{ choices: MapChoices; filters: Filters; layout: string | null }> {
  try {
    const layout = await Storage.getItem(LAYOUT);
    return {
      choices: parseChoices(await Storage.getItem(VIEW)),
      filters: forTimeline(parseFilters(await Storage.getItem(FILTERS))),
      layout: typeof layout === "string" ? layout : null,
    };
  } catch (error) {
    console.error(`proji: could not read the saved map choices, so the defaults apply: ${error}`);
    return { choices: DEFAULT_CHOICES, filters: NO_FILTERS, layout: null };
  }
}

function save(key: string, value: string) {
  // The choice applies until the app closes even if saving fails.
  Storage.setItem(key, value).catch((error: unknown) => {
    console.error(`proji: could not save a map choice, so it will not survive a restart: ${error}`);
  });
}

export const saveMapChoices = (choices: MapChoices) => save(VIEW, choicesText(choices));
export const saveMapFilters = (filters: Filters) => save(FILTERS, filtersText(filters));
/** Saves Rust's text of the layout values (`MapTuning.saved`). */
export const saveMapLayout = (text: string) => save(LAYOUT, text);
