// Whether the sidebar is hidden, for each view. The choices go into NSH `Storage`, one key for
// each view (`sidebar.issues`). Until a view exists, the one view is "none".

import { computed, effect, signal, Storage, untracked } from "nsh";

/** The key of the "no view" choice. */
export const NO_VIEW = "none";

const PREFIX = "sidebar.";

/** The sidebar's choice for the current view. `viewKey` is the current view's key, read again when
 * it changes. Call it in a component: it starts an `effect`. */
export function createSidebarChoice(viewKey: () => string) {
  /** The views whose sidebar is hidden. Others show it. */
  const hiddenViews = signal<Record<string, boolean>>({});
  const loaded = new Set<string>();
  const changed = new Set<string>();

  async function load(key: string) {
    if (loaded.has(key)) return;
    loaded.add(key);
    try {
      // A missing or unreadable value leaves the sidebar showing. A choice made before the read
      // finished wins.
      if ((await Storage.getItem(PREFIX + key)) === "hidden" && !changed.has(key)) {
        hiddenViews.update((views) => ({ ...views, [key]: true }));
      }
    } catch {
      // The sidebar stays visible.
    }
  }
  effect(() => {
    const key = viewKey();
    untracked(() => void load(key));
  });

  return {
    /** Whether the current view's sidebar is hidden. */
    hidden: computed(() => hiddenViews()[viewKey()] === true),
    /** Shows the sidebar if it is hidden, hides it if it shows, and saves the choice. */
    toggle() {
      const key = untracked(viewKey);
      changed.add(key);
      const hidden = !untracked(hiddenViews)[key];
      hiddenViews.update((views) => ({ ...views, [key]: hidden }));
      // The choice applies until the app closes even if saving fails.
      Storage.setItem(PREFIX + key, hidden ? "hidden" : "shown").catch((error: unknown) => {
        console.error(`proji: could not save the sidebar choice, so it will not survive a restart: ${error}`);
      });
    },
  };
}
