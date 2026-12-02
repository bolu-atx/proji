// Whether a side pane shows, for each view: the sidebar, and the details pane with its own prefix.
// The choices go into NSH `Storage`, one key for each view (`sidebar.issues`, `details.issues`).
// Until a view exists, the one view is "none".
//
// The saved choices of every known view are read once at startup. Until the read is over the sidebar
// does not show, so it never shows and then hides. The read is over when it finishes, when a read
// fails (that view shows its sidebar), or after `READ_LIMIT_MS`, whichever comes first. A result
// after that changes nothing. A toggle before then wins over the saved value.

import { cleanup, computed, signal, Storage, untracked } from "nsh";

/** The key of the "no view" choice. */
export const NO_VIEW = "none";

/** How long the startup read may take before the sidebar shows by default. */
export const READ_LIMIT_MS = 300;

const PREFIX = "sidebar.";

/** The sidebar's choice for the current view. `viewKey` is the current view's key, read again when
 * it changes. `known` are the keys of every view, with `NO_VIEW`. Call it in a component. */
export function createSidebarChoice(viewKey: () => string, known: readonly string[], hiddenByDefault: (view: string) => boolean = () => false,
  /** Reads one saved value. A test gives a slow one, because a stand-in for `Storage.getItem` is awaited by `open`. */
  readItem: (key: string) => Promise<string | null> = (key) => Storage.getItem(key),
  /** The start of each saved key: `sidebar.` or `details.`. */
  prefix = PREFIX,
) {
  /** The views whose sidebar is hidden. Others show it. */
  const hiddenViews = signal<Record<string, boolean>>({});
  /** The views whose choice a person made. A saved value never replaces it. */
  const touched = signal<Record<string, boolean>>({});
  /** The startup read is over (done, failed or out of time). */
  const settled = signal(false);

  let over = false;
  function finish(saved: Record<string, boolean>) {
    if (over) return; // a late result changes nothing
    over = true;
    hiddenViews.update((now) => {
      const next = { ...now };
      for (const [key, hidden] of Object.entries(saved)) if (!untracked(touched)[key]) next[key] = hidden;
      return next;
    });
    settled.set(true);
  }

  // A missing, unreadable or odd value leaves that view's sidebar showing.
  // A view with no saved choice has none here: `hiddenByDefault` decides for it (the timeline starts with
  // the sidebar hidden in a small window). A saved "shown" or "hidden" wins over the default.
  const reads = known.map((key) =>
    Promise.resolve()
      .then(() => readItem(prefix + key))
      .then((value): [string, boolean | null] => [key, value === "hidden" ? true : value === "shown" ? false : null])
      .catch((): [string, boolean | null] => [key, null]),
  );
  void Promise.all(reads).then((pairs) => finish(Object.fromEntries(pairs.filter((pair): pair is [string, boolean] => pair[1] !== null))));
  const timer = setTimeout(() => finish({}), READ_LIMIT_MS);
  cleanup(() => clearTimeout(timer));

  /** Whether the current view's sidebar shows now. */
  const shown = computed(() => (settled() || touched()[viewKey()] === true) && !(hiddenViews()[viewKey()] ?? hiddenByDefault(viewKey())));

  return {
    shown,
    /** Shows the sidebar if it is not showing, hides it if it shows, and saves the choice. */
    toggle() {
      const key = untracked(viewKey);
      const hidden = untracked(shown);
      touched.update((now) => ({ ...now, [key]: true }));
      hiddenViews.update((now) => ({ ...now, [key]: hidden }));
      // The choice applies until the app closes even if saving fails.
      Storage.setItem(prefix + key, hidden ? "hidden" : "shown").catch((error: unknown) => {
        console.error(`proji: could not save the ${prefix.slice(0, -1)} choice, so it will not survive a restart: ${error}`);
      });
    },
  };
}
