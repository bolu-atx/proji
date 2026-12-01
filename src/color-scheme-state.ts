// Light or dark. With no saved choice the app follows the Mac. The choice is the only thing that goes into NSH `Storage`.

import { colorScheme, setColorScheme, Storage, untracked } from "nsh";

const STORAGE_KEY = "colorScheme";

let changed = false;

function choose(scheme: "light" | "dark" | "system") {
  changed = true;
  setColorScheme(scheme);
  // The choice applies until the app closes even if saving fails.
  Storage.setItem(STORAGE_KEY, scheme).catch((error: unknown) => {
    console.error(`proji: could not save the light or dark choice, so it will not survive a restart: ${error}`);
  });
}

/** Shows the other one of light and dark, and saves the choice. */
export function toggleColorScheme() {
  choose(untracked(colorScheme) === "dark" ? "light" : "dark");
}

/** Follows the Mac again. */
export function followSystemColorScheme() {
  choose("system");
}

/** Reads the saved choice. A missing, unknown or unreadable value follows the Mac. A choice made before the read
 * finished wins. */
export async function loadColorScheme() {
  try {
    const saved = await Storage.getItem(STORAGE_KEY);
    if (!changed && (saved === "light" || saved === "dark")) setColorScheme(saved);
  } catch {
    // The app follows the Mac.
  }
}
