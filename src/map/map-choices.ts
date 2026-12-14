// What the relation map remembers in NSH `Storage` (stories 10.1 and 10.3): the scope, the hierarchy and the switches
// of the links and of closed issues (`map.view`, one JSON object), and the label and epic filters (`map.filters`, the
// same text as the list's, `issues/choices.ts`). Only choices are saved, never issue text. A missing, old or bad value
// gives the default. Which lanes are open is not saved: it lasts while the window shows the same map.

import { Storage } from "nsh";
import type { Filters } from "jira";

import { filtersText, forTimeline, NO_FILTERS, parseFilters } from "../issues/choices";

const VIEW = "map.view";
const FILTERS = "map.filters";
/** The values of the layout dialog (story 10.2), which story 10.3 removed. The first read deletes them. */
const OLD_LAYOUT = "map.layout";

/** How deep the tree goes: epic → story → subtask, epic → story, or blocker order only. Rust gives the words. */
export type MapHierarchy = "full" | "stories" | "blockers";

/** The order that `Shift+P` goes through. */
export const HIERARCHIES: readonly MapHierarchy[] = ["full", "stories", "blockers"];

/** The scope, the hierarchy and the switches. */
export interface MapChoices {
  /** The connected group of the selected issue, or the whole project. */
  scope: "group" | "project";
  hierarchy: MapHierarchy;
  /** Show every closed issue in scope, not only the ones that block open work. */
  closed: boolean;
  blocks: boolean;
  parents: boolean;
  others: boolean;
}

export const DEFAULT_CHOICES: MapChoices = { scope: "group", hierarchy: "full", closed: false, blocks: true, parents: true, others: true };

/** The saved switches: JSON text of a plain object. Anything else is the default. */
export function parseChoices(value: unknown): MapChoices {
  if (typeof value !== "string" || value.length > 300) return DEFAULT_CHOICES;
  try {
    const data: unknown = JSON.parse(value);
    if (typeof data !== "object" || data === null || Array.isArray(data)) return DEFAULT_CHOICES;
    const record = data as Record<string, unknown>;
    const flag = (key: keyof MapChoices, fallback: boolean) => (typeof record[key] === "boolean" ? (record[key] as boolean) : fallback);
    const hierarchy = HIERARCHIES.find((one) => one === record["hierarchy"]) ?? "full";
    return {
      scope: record["scope"] === "project" ? "project" : "group",
      hierarchy,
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
  const { scope, hierarchy, closed, blocks, parents, others } = choices;
  return JSON.stringify({ scope, hierarchy, closed, blocks, parents, others });
}

/** Reads what is saved. A failed read gives the defaults. It never rejects. */
export async function loadMapChoices(): Promise<{ choices: MapChoices; filters: Filters }> {
  try {
    if ((await Storage.getItem(OLD_LAYOUT)) !== null) await Storage.removeItem(OLD_LAYOUT);
    return {
      choices: parseChoices(await Storage.getItem(VIEW)),
      filters: forTimeline(parseFilters(await Storage.getItem(FILTERS))),
    };
  } catch (error) {
    console.error(`proji: could not read the saved map choices, so the defaults apply: ${error}`);
    return { choices: DEFAULT_CHOICES, filters: NO_FILTERS };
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
