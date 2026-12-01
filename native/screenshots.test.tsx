// NOT IN THE GATE, and not run by the author. It takes screenshots of the rail test app, of the
// setup screen (every state), of the issue list (every main state, both layouts) and of the project timeline (Gantt) at 1280x800 and
// 1000x640, in light and dark, for the visual checks of stories 2.2, 2.3, 2.5 and 2.6. Its name has `.test.`,
// so `nsh test` finds it, but `scripts/verify.sh` skips `native/`. Run it from the
// repository root in a real macOS window, then look at every image:
//
//   nsh test --target macos native/screenshots.test.tsx
//
// The images go to `.nsh/shots/` (ignored by git). Look for the checks listed in docs/design.md,
// "Review", and for these: the Inter font (not the system font), crisp icons that follow the text
// color, the window buttons clear of the title bar's sidebar button, a visible divider, and the
// rail's current view marked by more than color. For the list also look for: the tree indent (20 points
// a level, five levels, then the level number "L6" and up), arrows that line up with rows that have none,
// dimmed parents, the "Parent not available" and loop warnings, labels that hide in the narrow window,
// long titles cut with "…", the sticky group headers in the status layout, the selected row (a fill and
// a bar), the details pane, the banner above saved issues, and each empty or error state with its one
// button. The sample data is made up (src/issues/sample-data.ts). The script never presses "o" or
// Cmd+Shift+C: the test app has the real `Views.issueUrl` and a real clipboard.

import { expect, open, test } from "nsh/test";

// Each of these takes many pictures of a real window, which is slow. Every wait inside keeps its own limit.
const MANY_PICTURES_MS = 180_000;

const SIZES = [
  ["1280x800", 1280, 800],
  ["1000x640", 1000, 640],
] as const;

// Neither app calls `jira`. The real App.tsx is not opened here: it runs `Setup.check()` at start, and
// a macOS test window cannot replace that. The setup app shows scripted results (src/setup/test-app.tsx).
const STATES = ["good", "bad-project", "many-problems", "not-finished", "no-config"] as const;

// The issue list: the scenarios of src/issues/scenarios.ts. A scenario that shows a list is taken in both
// layouts. "mine" is the default view, "all" has the whole sample project (deep chain, long title).
const LIST_STATES = [
  ["loading", "mine"],
  ["syncing", "mine"],
  ["empty-store", "mine"],
  ["empty-view", "mine"],
  ["setup", "mine"],
  ["setup-banner", "all"],
  ["error-saved", "all"],
  ["error-none", "mine"],
  ["stale", "all"],
  ["sync-busy", "all"],
  ["sync-queued", "all"],
  ["sync-paused", "all"],
  ["sync-waiting", "all"],
  ["sync-failed", "all"],
] as const;

// The details pane (story 4.1): every state of src/issues/scenarios.ts that starts with "details". Each shows the
// selected issue APP-100 in the view "all", with the details pane at its starting width. Look for: the row
// summary at once, the properties with "Unknown" in muted text, the description with its list and link,
// code and table in the long one, the comments with author and date, a notice with a warning icon ABOVE the saved
// details, a small progress line while refreshing, the notes for no description, content that cannot be shown and a
// document that is too large, a focus outline on the list when you Tab to it, and the same states in both themes. The
// status layout selects a group header first: its details say to select an issue.
const DETAIL_STATES = ["details", "details-long", "details-loading", "details-refreshing", "details-offline", "details-failed", "details-not-available", "details-empty", "details-unsupported", "details-large", "details-unknown"] as const;

for (const [name, width, height] of SIZES) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`screenshot: rail app, ${name}, ${colorScheme}`, async () => {
      const window = await open("../src/layout/test-app.tsx");
      // `setViewport` is required: without it a macOS test window is phone-sized (docs/verification.md).
      await window.setViewport(width, height);
      await window.setColorScheme(colorScheme);
      await window.waitFor("id:hint-bar");
      await window.keyboard.press("mod+1");
      await window.waitFor("id:rail:issues:current");
      const png = await window.screenshot(`.nsh/shots/rail-${name}-${colorScheme}.png`);
      expect(png.length).toBeGreaterThan(1000);
    });

    for (const layout of ["tree", "status"] as const) {
      test(`screenshot: issue list, ${layout}, ${name}, ${colorScheme}`, async () => {
        for (const view of ["mine", "all"] as const) {
          const window = await open("../src/issues/test-app.tsx", {
            host: { params: { scenario: "list" } },
            storage: { "issues.view": view, [`issues.layout.${view}`]: layout },
          });
          await window.setViewport(width, height);
          await window.setColorScheme(colorScheme);
          await window.waitFor("id:list");
          await window.keyboard.press("j"); // a selected row below the first, with its details
          await window.keyboard.press("j");
          await window.screenshot(`.nsh/shots/list-${view}-${layout}-${name}-${colorScheme}.png`);
          // A closed parent (tree) or group (status).
          await window.keyboard.press("space");
          await window.screenshot(`.nsh/shots/list-${view}-${layout}-closed-${name}-${colorScheme}.png`);
          // The end of the list: the deep chain and the long title are in "all".
          await window.scroll("id:list", 4000);
          await window.screenshot(`.nsh/shots/list-${view}-${layout}-scrolled-${name}-${colorScheme}.png`);
        }
      });
    }

    test(`screenshot: issue list, every other state, ${name}, ${colorScheme}`, async () => {
      for (const [scenario, view] of LIST_STATES) {
        const window = await open("../src/issues/test-app.tsx", {
          host: { params: { scenario } },
          storage: { "issues.view": view, [`issues.layout.${view}`]: "tree" },
        });
        await window.setViewport(width, height);
        await window.setColorScheme(colorScheme);
        // Every state shows one of these (the loading state never leaves "state:loading").
        await window.waitUntil(() => ["state:loading", "state:syncing", "state:empty", "state:error", "setup-summary", "banner", "list"].some((id) => window.shows(`id:${id}`)), { timeout: 10000 });
        await window.screenshot(`.nsh/shots/state-${scenario}-${name}-${colorScheme}.png`);
      }
    }, MANY_PICTURES_MS);

    test(`screenshot: details pane, every state, ${name}, ${colorScheme}`, async () => {
      for (const scenario of DETAIL_STATES) {
        const window = await open("../src/issues/test-app.tsx", {
          host: { params: { scenario } },
          storage: { "issues.view": "all", "issues.layout.all": "tree" },
        });
        await window.setViewport(width, height);
        await window.setColorScheme(colorScheme);
        await window.waitFor("id:details:list");
        await window.waitFor("id:details:title");
        await window.screenshot(`.nsh/shots/details-${scenario}-${name}-${colorScheme}.png`);
        if (scenario === "details-long") {
          // The keyboard scrolls the list when it has the focus: Enter moves it there.
          await window.keyboard.press("enter");
          await window.keyboard.press("pagedown");
          await window.screenshot(`.nsh/shots/details-${scenario}-scrolled-${name}-${colorScheme}.png`);
        }
      }
      // A group header is selected first in the status layout: the pane says to select an issue.
      const grouped = await open("../src/issues/test-app.tsx", {
        host: { params: { scenario: "details" } },
        storage: { "issues.view": "all", "issues.layout.all": "status" },
      });
      await grouped.setViewport(width, height);
      await grouped.setColorScheme(colorScheme);
      await grouped.waitFor("id:details:group");
      await grouped.screenshot(`.nsh/shots/details-group-${name}-${colorScheme}.png`);
    });

    // Story 4.2: the relationships in the details pane. Made-up data (sample-data.ts, sample-relations.ts). Look for: the
    // sections in order (Parents as a path, Children with a done count, Blocked by with "Open" or "Not known whether it is done"
    // in words next to the status, Blocks, Other links in groups named for their direction), an issue that is not saved with
    // its "Not saved here" line, the cursor on one entry (fill and a bar at its left edge, not only colour) after `r`, the
    // Back and Forward buttons (disabled before there is a step), a pane that fits 1000x640 in both themes, and the pane
    // that shows an issue the view does not (with Rust's sentence about it).
    test(`screenshot: relationships, ${name}, ${colorScheme}`, async () => {
      const window = await open("../src/issues/test-app.tsx", {
        host: { params: { scenario: "details" } },
        storage: { "issues.view": "all", "issues.layout.all": "tree" },
      });
      await window.setViewport(width, height);
      await window.setColorScheme(colorScheme);
      await window.waitFor("id:details:list");
      await window.waitFor("id:rel:children:120");
      await window.screenshot(`.nsh/shots/relations-children-${name}-${colorScheme}.png`);
      await window.press("id:row:151"); // a blocker, links, one of them not saved
      await window.waitFor("id:rel:blocked-by:144");
      await window.screenshot(`.nsh/shots/relations-blockers-${name}-${colorScheme}.png`);
      await window.keyboard.press("r");
      await window.keyboard.press("j");
      await window.screenshot(`.nsh/shots/relations-cursor-${name}-${colorScheme}.png`);
      await window.press("id:rel:link:151>800"); // not saved: what the link says
      await window.waitFor("id:details:notes");
      await window.screenshot(`.nsh/shots/relations-unsaved-${name}-${colorScheme}.png`);
      await window.keyboard.press("mod+[");
      await window.waitFor("id:rel:blocked-by:144");
      await window.screenshot(`.nsh/shots/relations-back-${name}-${colorScheme}.png`);
    });

    // Story 4.3: sorted, filtered and no-match lists, and the open menus. Made-up data (sample-data.ts).
    // Look for: the chips row with a remove button on each chip and "Clear filters", the header count
    // "3 of 25 issues", dimmed parents of matches, the filter button filled while a filter is on, the
    // check mark in each checked row (not only a fill), the counts at the right edge, the "no longer
    // available" row, the focus ring on the first row of a menu, and the popup's border and shadow in both themes.
    test(`screenshot: issue list, sorted, filtered and no match, ${name}, ${colorScheme}`, async () => {
      const cases = [
        ["sorted-priority", "tree", { "issues.sort.all": JSON.stringify({ key: "priority", reverse: false }) }],
        ["sorted-key-reversed", "status", { "issues.sort.all": JSON.stringify({ key: "key", reverse: true }) }],
        ["filtered-version", "tree", { "issues.filters.all": JSON.stringify({ versions: ["version:7"] }) }],
        ["filtered-version", "status", { "issues.filters.all": JSON.stringify({ versions: ["version:7"] }) }],
        ["filtered-two-types", "tree", { "issues.filters.all": JSON.stringify({ statuses: ["status:done:Done"], assignees: ["user:u1", "none"] }) }],
        ["filtered-missing", "tree", { "issues.filters.all": JSON.stringify({ labels: ["label:gone", "label:ops"] }) }],
        ["no-match", "tree", { "issues.filters.all": JSON.stringify({ labels: ["label:nothing"] }) }],
        // Story 4.5. Made-up blockers (sample-data.ts): APP-151 and APP-160 are blocked (octagon, count), APP-144, APP-151 and
        // OPS-31 block open work (arrow into a wall, count), APP-115 is unknown (question mark, no count), APP-120 is done with an
        // open blocker (no marker). Look for: three different shapes, markers right-aligned in one column next to the date,
        // labels hidden before markers at 1000x640, and in the closed rows the "1 below" mark (fill and arrow) of a closed parent.
        ["blocked-markers", "tree", { "issues.closed.all": JSON.stringify(["110"]) }],
        ["blocked-markers", "status", {}],
        ["blocked-closed-parent", "tree", { "issues.closed.all": JSON.stringify(["100", "110", "170"]) }],
        ["filtered-blocked", "tree", { "issues.filters.all": JSON.stringify({ blocked: ["blocked:blocked", "blocked:unknown"] }) }],
        ["filtered-blocked", "status", { "issues.filters.all": JSON.stringify({ blocked: ["blocked:blocking"] }) }],
      ] as const;
      for (const [label, layout, extra] of cases) {
        const window = await open("../src/issues/test-app.tsx", {
          host: { params: { scenario: "list" } },
          storage: { "issues.view": "all", "issues.layout.all": layout, ...extra },
        });
        await window.setViewport(width, height);
        await window.setColorScheme(colorScheme);
        await window.waitUntil(() => window.shows("id:list") || window.shows("id:state:empty"), { timeout: 10000 });
        await window.screenshot(`.nsh/shots/list-${label}-${layout}-${name}-${colorScheme}.png`);
      }
      // The menus: the types, the values of one type, a search, a sort.
      const menu = await open("../src/issues/test-app.tsx", {
        host: { params: { scenario: "list" } },
        storage: { "issues.view": "all", "issues.layout.all": "tree", "issues.filters.all": JSON.stringify({ versions: ["version:7"], labels: ["label:gone"] }) },
      });
      await menu.setViewport(width, height);
      await menu.setColorScheme(colorScheme);
      await menu.waitFor("id:state:empty"); // no issue has both
      await menu.keyboard.press("f");
      await menu.waitFor("id:filter-types");
      await menu.screenshot(`.nsh/shots/filter-types-${name}-${colorScheme}.png`);
      await menu.press("label:Label, 1 chosen");
      await menu.waitFor("id:filter-choices");
      await menu.screenshot(`.nsh/shots/filter-values-${name}-${colorScheme}.png`);
      // Story 4.5: the Blocked type has three choices that always show, with counts and a second line.
      await menu.press("id:filter-back");
      await menu.press("label:Blocked");
      await menu.waitFor("id:filter-choices");
      await menu.screenshot(`.nsh/shots/filter-blocked-${name}-${colorScheme}.png`);
      await menu.press("id:filter-back");
      await menu.press("label:Label, 1 chosen");
      await menu.waitFor("id:filter-choices");
      await menu.type("id:filter-choices", "o");
      await menu.screenshot(`.nsh/shots/filter-search-${name}-${colorScheme}.png`);
      await menu.keyboard.press("escape");
      await menu.keyboard.press("escape");
      await menu.keyboard.press("escape");
      await menu.press("id:sort-button");
      await menu.waitFor("id:sort-menu");
      await menu.screenshot(`.nsh/shots/sort-menu-${name}-${colorScheme}.png`);
    }, MANY_PICTURES_MS);

    // Stories 5.1 to 5.3: the project timeline (Gantt), at both sizes and in both themes, with made-up data that has a
    // bar, a diamond (due only), a start marker, a start after its due day, a done issue, a late issue, parents with no
    // dates (a thin bracket), a blocker that conflicts, a marker for an issue with no dates and one in another project.
    // Look for: the name column that stays while the dates scroll, rows 36 high that line up with their bars, bars
    // in the status colors AND the status icon in the name column, today's line in front, weekend bands behind the bars
    // in the week zoom, the warning icons next to the bars with their words, the elbow blocker lines (and the icon of a
    // conflict at the blocked bar), markers with the other issue's key, the date headings that stay at the top, "Today"
    // above its line, the notice about old closed issues (always there), the filter chips, the details over the dates at
    // 1000x640 and beside them at 1280x800, the sidebar hidden at 1000x640, and each state with its one button.
    test(`screenshot: project timeline, ${name}, ${colorScheme}`, async () => {
      const base = { "app.view": "gantt", "gantt.project": "1" };
      const cases: [string, string, Record<string, string>, string[]][] = [
        ["month", "list", base, []],
        ["month-selected-blockers", "list", base, ["j", "j", "j", "j", "j", "j", "b"]],
        ["week", "list", { ...base, "gantt.view.1": JSON.stringify({ zoom: "week", position: null, names: 320, blockers: true, noDates: false }) }, []],
        ["quarter", "list", { ...base, "gantt.view.1": JSON.stringify({ zoom: "quarter", position: null, names: 320, blockers: false, noDates: false }) }, []],
        ["closed-rows", "list", { ...base, "gantt.closed.1": JSON.stringify(["100", "110"]) }, []],
        ["no-dates-only", "list", { ...base, "gantt.view.1": JSON.stringify({ zoom: "month", position: null, names: 320, blockers: false, noDates: true }) }, []],
        ["filtered-label", "list", { ...base, "gantt.filters.1": JSON.stringify({ labels: ["label:sync"] }) }, []],
        ["no-match", "list", { ...base, "gantt.filters.1": JSON.stringify({ labels: ["label:nothing"] }) }, []],
        ["wide-names", "list", { ...base, "gantt.view.1": JSON.stringify({ zoom: "month", position: null, names: 480, blockers: false, noDates: false }) }, []],
        ["details", "list", base, ["j", "j", "j", "enter"]],
        ["sidebar", "list", { ...base, "sidebar.gantt": "shown" }, []],
        ["choose-project", "list", { "app.view": "gantt" }, []],
        ["loading", "loading", base, []],
        ["syncing", "syncing", base, []],
        ["empty-store", "empty-store", base, []],
        ["error-saved", "error-saved", base, []],
        ["error-none", "error-none", base, []],
        ["sync-failed", "sync-failed", { ...base, "sidebar.gantt": "shown" }, []],
      ];
      for (const [label, scenario, storage, keys] of cases) {
        const window = await open("../src/issues/test-app.tsx", { host: { params: { scenario } }, storage });
        await window.setViewport(width, height);
        await window.setColorScheme(colorScheme);
        await window.waitUntil(() => ["gantt-body", "state:loading", "state:syncing", "state:empty", "state:error", "state:choose", "state:failed"].some((id) => window.shows(`id:${id}`)), { timeout: 10000 });
        for (const key of keys) await window.keyboard.press(key);
        await window.screenshot(`.nsh/shots/gantt-${label}-${name}-${colorScheme}.png`);
      }
    }, MANY_PICTURES_MS);

    // The find window (stories 6.1 and 6.2): Cmd+F with no text, with text, and each state of src/issues/scenarios.ts that starts
    // with "find". The Jira states press Cmd+Enter, as a person would. Look for: the rows (status icon, key, title, the words
    // after it), the highlighted row, the "From Jira" section and its header, a row that is not saved with its sentence, the
    // footer (the cut, the loaded count, the sentences, the three buttons), the error with its button, and both themes.
    test(`screenshot: find window, every state, ${name}, ${colorScheme}`, async () => {
      const cases: [string, string, string][] = [
        ["empty-text", "find", ""],
        ["typed", "find", "APP-14"],
        ["no-match", "find", "zzzzzz"],
        ["loading", "find-loading", ""],
        ["failed", "find-failed", ""],
        ["no-saved", "find-empty", ""],
        ["cut", "find-cut", "app"],
        ["jira-row", "find", "retry"],
        ["jira", "find-jira", "retry"],
        ["jira-more", "find-jira-more", "retry"],
        ["jira-offline", "find-jira-offline", "retry"],
        ["jira-waiting", "find-jira-waiting", "retry"],
      ];
      for (const [label, scenario, text] of cases) {
        const window = await open("../src/issues/test-app.tsx", { host: { params: { scenario } }, storage: { "issues.view": "all", "issues.layout.all": "tree" } });
        await window.setViewport(width, height);
        await window.setColorScheme(colorScheme);
        await window.waitUntil(() => window.shows("id:list") || window.shows("id:state:empty"), { timeout: 10000 }); // "find-empty" has no list
        await window.keyboard.press("mod+f");
        await window.waitFor("id:find-command");
        if (text !== "") await window.type("label:Find an issue", text);
        if (label.startsWith("jira") && label !== "jira-row") await window.keyboard.press("mod+enter");
        await window.waitUntil(() => ["find-loading", "find-error", "find-empty", "find-footer"].some((id) => window.shows(`id:${id}`)), { timeout: 10000 });
        await window.screenshot(`.nsh/shots/find-${label}-${name}-${colorScheme}.png`);
      }
    }, MANY_PICTURES_MS);

    test(`screenshot: setup screen, every state, ${name}, ${colorScheme}`, async () => {
      const window = await open("../src/setup/test-app.tsx");
      await window.setViewport(width, height);
      await window.setColorScheme(colorScheme);
      await window.waitFor("id:setup-summary");
      for (const [index, state] of STATES.entries()) {
        if (index > 0) {
          await window.press("id:setup-check");
          await window.waitUntil(() => window.enabled("id:setup-check"));
        }
        const png = await window.screenshot(`.nsh/shots/setup-${state}-${name}-${colorScheme}.png`);
        expect(png.length).toBeGreaterThan(1000);
      }
      // The slow check: the old result stays while the next one runs.
      await window.press("id:setup-check");
      await window.waitFor("id:setup-rechecking");
      await window.screenshot(`.nsh/shots/setup-rechecking-${name}-${colorScheme}.png`);
    });
  }
}

// Settings (story 6.3): src/settings/test-app.tsx with its stand-in (made-up data, no Rust). Look for: the heading
// and the offline line, the read-only connection facts, the project and field rows with their IDs after "Load", the
// period field with its usual choices, the review box (what changes, what may be removed, the rewrite note), the token
// section (masked field, links, expiry, plain text warning, the yes box), the paths, the Disconnect panel (what goes,
// in order, with real-looking paths, what stays, the revoke link, Cancel as the primary button) and the discard panel.
// Not run by the author.
const SETTINGS_STATES = [
  ["default", {}],
  ["test-run", { view: "test" }],
  ["env-token", { view: "env" }],
  ["broken", { view: "broken" }],
] as const;

for (const [name, width, height] of SIZES) {
  for (const colorScheme of ["light", "dark"] as const) {
    for (const [state, params] of SETTINGS_STATES) {
      test(`screenshot: settings ${state}, ${name}, ${colorScheme}`, async () => {
        const window = await open("../src/settings/test-app.tsx", { host: { params } });
        await window.setViewport(width, height);
        await window.setColorScheme(colorScheme);
        await window.waitFor("id:settings-title");
        const png = await window.screenshot(`.nsh/shots/settings-${state}-${name}-${colorScheme}.png`);
        expect(png.length).toBeGreaterThan(1000);
      });
    }
    test(`screenshot: settings review, token and disconnect, ${name}, ${colorScheme}`, async () => {
      const window = await open("../src/settings/test-app.tsx");
      await window.setViewport(width, height);
      await window.setColorScheme(colorScheme);
      await window.waitFor("id:settings-tab-sync");
      await window.press("id:settings-tab-sync");
      await window.waitFor("id:settings-days");
      await window.press("id:settings-load");
      await window.waitFor("id:settings-project-list");
      await window.press("id:settings-days-30");
      await window.press("id:settings-check");
      await window.waitFor("id:settings-review");
      const first = await window.screenshot(`.nsh/shots/settings-review-${name}-${colorScheme}.png`);
      expect(first.length).toBeGreaterThan(1000);
      await window.press("id:settings-tab-account");
      await window.type("id:settings-token", "FAKE-screenshot-token");
      await window.press("id:settings-token-check");
      await window.waitFor("id:settings-token-save");
      await window.press("id:settings-disconnect");
      await window.waitFor("id:settings-disconnect-panel");
      const second = await window.screenshot(`.nsh/shots/settings-disconnect-${name}-${colorScheme}.png`);
      expect(second.length).toBeGreaterThan(1000);
    });
  }
}

// Planning and Sprint (stories 7.2 and 7.3), NOT RUN. The stand-in has a made-up board (src/boards/stand-in.ts): board 7 is ready,
// 8 is a kanban board, 9 was never read, 10 has no permission, 11 has no sprints, 12 failed. Look for: the groups in order (active,
// future, backlog) with their dates, counts and points, the epic sidebar with a progress bar AND its text, a row in two groups,
// the selected row (a fill and a bar), blocked markers with different shapes, the lanes with their limits (a warning icon AND a
// sentence for a broken limit), the unmapped lane, the header with days left, the closed sprint's warning, each state with its one
// sentence and button, and the same in both themes and both sizes. Both views use the saved board of the test (storage).
const BOARD_STATES = [["8", "state:board"], ["9", "state:board"], ["10", "state:board"], ["11", "state:board"], ["12", "state:board"]] as const;

for (const [name, width, height] of SIZES) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`screenshot: Planning, ${name}, ${colorScheme}`, async () => {
      const storage = { "boards.project": "APP", "boards.board.APP": "7", "app.view": "planning" };
      const window = await open("../src/issues/test-app.tsx", { host: { params: { scenario: "list" } }, storage });
      await window.setViewport(width, height);
      await window.setColorScheme(colorScheme);
      await window.waitFor("id:row:sprint:1");
      await window.keyboard.press("j");
      await window.keyboard.press("j");
      await window.screenshot(`.nsh/shots/planning-${name}-${colorScheme}.png`);
      await window.press("id:epic:epic:50"); // a filter: both amounts, a chip
      await window.screenshot(`.nsh/shots/planning-filtered-${name}-${colorScheme}.png`);
      await window.keyboard.press("mod+3");
      await window.waitFor("id:lanes");
      await window.screenshot(`.nsh/shots/sprint-${name}-${colorScheme}.png`);
      await window.press("id:sprint:3"); // a closed sprint: the warning
      await window.waitFor("id:sprint-closed-warning");
      await window.screenshot(`.nsh/shots/sprint-closed-${name}-${colorScheme}.png`);
    });

    test(`screenshot: Planning and Sprint, board states, ${name}, ${colorScheme}`, async () => {
      for (const [board, id] of BOARD_STATES) {
        for (const key of ["planning", "sprint"] as const) {
          const window = await open("../src/issues/test-app.tsx", {
            host: { params: { scenario: "list" } },
            storage: { "boards.project": "APP", "boards.board.APP": board, "app.view": key },
          });
          await window.setViewport(width, height);
          await window.setColorScheme(colorScheme);
          await window.waitFor(`id:${id}`, { timeout: 10000 });
          await window.screenshot(`.nsh/shots/${key}-state-${board}-${name}-${colorScheme}.png`);
        }
      }
      const none = await open("../src/issues/test-app.tsx", { host: { params: { scenario: "boards-none" } }, storage: { "app.view": "planning" } });
      await none.setViewport(width, height);
      await none.setColorScheme(colorScheme);
      await none.waitFor("id:state:noProject", { timeout: 10000 });
      await none.screenshot(`.nsh/shots/planning-no-project-${name}-${colorScheme}.png`);
    });
  }
}
