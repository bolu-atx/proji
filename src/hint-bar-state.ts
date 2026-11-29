// Whether the hint bar is hidden. The choice is the only thing that goes into NSH `Storage`.

import { signal, Storage } from "nsh";

const STORAGE_KEY = "hintBar";

/** Whether a person hid the bar. */
export const hintBarHidden = signal(false);

let changed = false;

/** Shows the bar if it is hidden, hides it if it shows, and saves the choice. */
export function toggleHintBar() {
  changed = true;
  const hidden = !hintBarHidden();
  hintBarHidden.set(hidden);
  // The choice applies until the app closes even if saving fails.
  Storage.setItem(STORAGE_KEY, hidden ? "hidden" : "shown").catch((error: unknown) => {
    console.error(`proji: could not save the hint bar choice, so it will not survive a restart: ${error}`);
  });
}

/** Reads the saved choice. A missing or unreadable value leaves the bar showing. A choice made
 * before the read finished wins. */
export async function loadHintBar() {
  try {
    if ((await Storage.getItem(STORAGE_KEY)) === "hidden" && !changed) hintBarHidden.set(true);
  } catch {
    // The bar stays visible.
  }
}
