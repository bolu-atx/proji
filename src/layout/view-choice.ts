// The last view that a person used, in NSH `Storage` (`app.view`). Only a known view ID is read back.

import { Storage } from "nsh";

const KEY = "app.view";

/** The saved view if it is one of `known`, else `null`. It never rejects. */
export async function loadLastView(known: readonly string[]): Promise<string | null> {
  try {
    const value = await Storage.getItem(KEY);
    return typeof value === "string" && known.includes(value) ? value : null;
  } catch (error) {
    console.error(`proji: could not read the last view, so the Issues view shows: ${error}`);
    return null;
  }
}

/** Saves the view. The choice applies until the app closes even if saving fails. */
export function saveLastView(id: string) {
  Storage.setItem(KEY, id).catch((error: unknown) => {
    console.error(`proji: could not save the last view, so it will not survive a restart: ${error}`);
  });
}
