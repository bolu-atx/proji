# Shortcuts

Shortcuts are a core part of proji. Every user action can be run from the
keyboard, and the app shows people which keys to use.

**Status:** the action list works (story 2.1). It is in `src/shortcuts/`, with the
hint bar and `Kbd`. The app's list (`src/app-actions.ts`) has these actions today: "Show or hide the hint bar"
(`Cmd+/`) and, from story 2.2 (`src/layout/layout-actions.ts`), "Show or hide the sidebar",
the next and previous pane, and wider and narrower for the focused pane. Stories 2.5 and 2.6 add the list's actions (`src/issues/issue-actions.ts`): the Issues view (`Cmd+1`), My Issues (`g i`), All Issues
(`g a`), next and previous issue (`j` `k` and the arrows, the only actions that repeat), open or close a row (`Space`),
`→` and `←`, `t`, open all and close all (no key), "Open in Jira" (`o`), "Copy issue key" (`y` or `Cmd+Shift+C`), "Copy issue link" (`Shift+Y`), "Open pull request on GitHub" (`Shift+O`), "Sync now" (`Cmd+R`, from story 3.1/3.4:
global, no key repeat) and "Read the saved issues again". Story 4.3 adds "Filter issues" (`f`, list context), "Clear filters" (enabled only while a filter is on), "Sort by updated", "Sort by created",
"Sort by priority", "Sort by key" and "Reverse the sort order" (no keys). Story 7.5 adds "Sort by due date" and
"Sort by assignee" (no keys). `f` is used by no other action. The list's keys need no `overFocused`
(NSH's `List` takes no keys: `nsh-core` `core/list.rs` has no key binding), but the movement and arrow actions set it
anyway. `Space` needs no `forFocus`: the main pane's focus stop is a plain view, and a focused button keeps its Space.
Story 2.3 adds "Check setup again"
(`setup.check`, `src/setup/setup-actions.ts`): it has no shortcut (`Cmd+R` is "Sync now"), and it is
disabled while a check runs. The connected onboarding adds "Set up again" (`setup.again`, group Setup, no keys, context
`global`, `src/setup/setup-actions.ts`): it opens onboarding. A window without onboarding (a test app) has no such action.
It shows as a button on the setup screen and in the banner when the problem is a setup problem. It reads
`Onboarding.status()` when it runs, so the site and email are current, and starts no check and no sync. The onboarding
screen binds its own actions (`onboarding.back`, Esc, in the `dialog` context) only while it is mounted: the Issues view
and its keys are not mounted then. Story 4.4 adds the command palette (`Cmd+K`) and the shortcut help
(`?`), both built from the same list, in `src/palette/`, and the hint bar's `?` button. Only an
`AppLayout` window has them: onboarding binds its own actions. There are no menus yet; every tooltip
takes its key from the list. Headless tests cover all of this: the palette,
the help, the hint bar's `?`, and the rows and ordering as plain data. Scripted keys worked in a real
window. No one has tried the palette or the help by hand yet. The story 1.3 probe is separate: the
user reported on 2026-11-29 that 1.3 is okay.

## One action list

Define every action once, in one typed list. Use that list for everything:

- key bindings
- buttons, menus and context menus
- the `Cmd+K` command palette
- tooltips and visible hints
- the `?` help screen

Each action has:

| Field | Purpose |
| --- | --- |
| `id` | Stable name, such as `issue.copyKey` |
| `label` | Short text that starts with a verb, such as "Copy issue key" |
| `group` | Section in the palette and help |
| `keys` | One or more shortcuts. Each is a single keystroke or a sequence. Can be empty |
| `contexts` | Where it works: one or more of global, list, planning, sprint, timeline, map, details, relations, settings or dialog (`settings` is the main area while the Settings view shows; `relations` is the details pane while its relationships have the focus; an action of the pane that should work there lists both). An action in several panes (such as "Copy issue key" in the list and details) lists them all. Global and dialog cannot be mixed with a pane |
| `enabled` | Whether it can run now |
| `run` | The code that the keyboard, mouse and palette all call |

- Only the shortcut code (`src/shortcuts/`) uses NSH's `keymap`. Feature code
  does not. Components get key labels from `src/shortcuts/labels.ts`.
  `scripts/verify.sh` fails if the word `keymap` appears in any other TS or TSX
  file, comments too: a test file cannot read source files, because `nsh.json`
  grants no `fs.read`.
- An action can set `repeat` (only movement does), `overFocused` (its key beats a
  focused `Tree`), `forFocus` (a plain Space or Enter takes the key before a
  focused control; off by default, so focused buttons keep these keys),
  `when: "always"` (its key fires while a text input has the focus, even when the
  input uses the keystroke itself; only for keystrokes that never type text) and
  `replacesGlobal`. `src/shortcuts/check.ts` checks the list, once for each context
  of an action.
- `run(id)`, which the mouse and the palette use, runs an action only if it could
  run now: it is global or in the focused pane, or in the open layer or its allow
  list, and it is enabled. Its keys do not matter.
- Components find a shortcut by action ID. Do not type shortcut text by hand.
- An action that depends on the selected issue uses its issue ID, not its row
  number.
- An action without a shortcut must still be in the palette.
- Ordinary text editing, `Tab`, and `Enter` or `Space` on a focused control
  keep their normal behavior. They do not need an entry in the list.

## Keys a person chooses (story 6.6)

The Shortcuts tab of Settings lists every action except the dialog and layer-only ones, in group order, with its keys
(`None` if it has none) and, once changed, its default. **Record** waits for one key press, with or without modifiers, and
saves it at once in place of the action's keys. A person cannot record a sequence such as `g i`; Reset puts one back. While
a row records, a layer that allows nothing blocks every app key, and `bindShortcuts` binds every keystroke (each key name
with each set of modifiers, except macOS's own) to that row, so the press reaches only the row. Esc cancels. macOS's own
keys never reach the row, so they cannot be chosen. A key that another action uses where this one runs (the same context,
or a global and a pane action; a dialog action meets only another dialog action) names that action: **Use it here** takes
the key from it, **Cancel** changes nothing. `checkActions` then checks the rest of the list with the new key. **Reset**
puts back one action's default and **Reset all to defaults** every default. Leaving the tab ends a recording.

Only the changes are saved, in NSH `Storage` as `shortcuts.overrides`: a map from action ID to keys (`src/shortcuts/overrides.ts`).
The defaults stay in the action list. An ID that no action has is ignored, and a key that does not parse drops its entry when
it is read. `bindShortcuts` applies the map, so the bindings, the hints, the tooltips (`keyOf`), the palette and the help all
follow at once. A changed action no longer claims `replacesGlobal`.

## Default keys

Add each shortcut with the feature that needs it. View keys do
nothing until that view exists. Tree, relationship, "Open in
Jira" and "Copy issue key" shortcuts also work in the timeline, except `t`.

| Action | Keys | Context |
| --- | --- | --- |
| Go to Issues, Planning, Sprint, Gantt or Map | `Cmd+1` to `Cmd+5` | Global |
| Show or hide sidebar | `Cmd+\` | Global |
| Show or hide the details pane | `Cmd+Shift+\` | Global. Saved for each view. Opening an issue's details (`Enter`) shows it again |
| Show or hide the hint bar | `Cmd+/` | Global |
| Go to the next or previous pane | `F6` / `Shift+F6` | Global |
| Make the focused pane wider or narrower | `Cmd+Option+→` / `Cmd+Option+←` | Global (works only in the sidebar and the details pane) |
| Reset the sidebar width | No key | Global (palette). A drag of the divider sets the width |
| Open command palette | `Cmd+K` | Global |
| Show keyboard shortcuts | `?` | Global |
| Find an issue (story 6.1) | `Cmd+F` | Global. Opens the find window from every view. It is in the palette. With the palette, the help or a menu open it does nothing (their layers block it); with the window open it closes it |
| Settings (story 6.3) | `Cmd+,` opens it from every view, `Esc` closes a panel and then leaves (it asks first if something is not saved; so does every other way out: `Cmd+1` to `Cmd+4`, the rail, the palette, `g i`, `g a` and a result of the find window), `Cmd+S` saves the checked settings, `Cmd+Enter` checks them | `settings` actions in the main area. The others (show a tab, load lists, check or save the token, change or keep what is allowed, disconnect, confirm, keep editing, discard) have no key and run from the buttons and the palette. An action whose result shows on another tab shows that tab first, except that "Turn off changes" also runs while Disconnect keeps its tab on screen. An action that says yes (save, save the token, allow, confirm) runs only on the tab that shows what it is for. Every key has a modifier or is Esc: typing never runs an action. `settings.confirmDisconnect` is enabled only while the Disconnect panel is open |
| In the find window (stories 6.1 and 6.2) | `Up` / `Down` or `Ctrl+P` / `Ctrl+N` move, `Enter` opens, `Cmd+Enter` searches Jira, `Cmd+O` opens the result in Jira, `Cmd+Shift+C` copies its key, `Esc` clears the text and then closes | `dialog` actions, enabled only while the window is open. Every one has a modifier: typing letters never runs an action |
| Sync now (the one action for `Cmd+R`) | `Cmd+R` | Global. It runs `startSync()`, a full sync, and refreshes the open issue's details once (story 4.1, no wait, no freshness check). The sync part is on during a quiet or busy delta and a Retry-After wait (Rust queues one full sync) and off when there is no session, the store is closed, a full sync runs or one is queued. The action itself stays on while an issue is open, so the issue is refreshed even when no sync can start, and no second sync starts. The sidebar button follows the sync part. Holding the key does not repeat it. |
| Change the status, the assignee, the labels, the parent; write a comment (stories 8.1 to 8.3, 8.5 and 8.12) | `s`, `a`, `l`, `p`, `c` | In the list, Planning, Sprint, timeline, details and relations; `a`, `p` and `c` also on the relation map. They act on the issue "Open in Jira" acts on (the shown issue while the focus is in the details, else the selected one), only if it is saved and has a key. The ID is read once, when the screen opens. Each screen is a layer (`changes`): while it is open no action key runs, and typing only types. `s`, `a`, `l`, `p` and `c` were free in every one of those contexts (`g a` and `g s` are sequences that start with `g`: they do not collide, and `changes-actions.test.ts` checks it) |
| Post the comment (story 8.3) | `Cmd+Enter` | While the comment editor is open. It is a GLOBAL action that the `changes` layer allows (`allow: ["changes.post"]`), enabled only while the editor is open and a post can start. It is not a `dialog` action because `find.searchJira` already has `Cmd+Enter` as one, and the checks refuse two actions with one key in one context. A plain `Return` types a new line. `Esc` saves the draft and closes the editor |
| Show the open changes, cancel a change before it is sent (story 8.10), check a change again, close it without checking, dismiss its message (stories 8.1 to 8.3) | none | `changes.list` is global (every open or unclear change, so one whose issue is not on screen can be found). `changes.cancel`, `changes.check`, `changes.close` and `changes.dismiss` work in the issue contexts and act on the first change of the shown issue that has that button; each change's own buttons act on that change. Nothing is called "Retry". "Close without checking" asks Rust's warning first, with Cancel in focus |
| Go to My Issues | `g` `i` | Global |
| Go to All Issues | `g` `a` | Global |
| Go to Planning, Sprint | `Cmd+2` or `g` `p`; `Cmd+3` or `g` `s` | Global (stories 7.2 and 7.3). The old plan for `g` `p` (go to a project) is dropped: the project of the boards is chosen in the view. `Esc`, `f`, `Enter`, `o`, `Cmd+Shift+C` and the list's `j`/`k`, `←`/`→` also work in Planning and Sprint; `Space`, "Open all" and "Close all" only in Planning |
| Choose a board | `b` | Planning and Sprint. "Choose a project for the boards", "Refresh this board", "Show the next sprint" and "Show the previous sprint" have no key (palette and buttons). "Reset the lane width" (Sprint only) has no key either: a drag of a lane edge sets the width |
| Move Planning rows (story 8.4) | `x` chooses the highlighted row, `m` (or its button) opens a menu with the other groups, then the four moves inside the group, `Shift+↑` / `Shift+↓` move, `Shift+Home` / `Shift+End` go first or last | Planning only. `Esc` clears the choice first. With no choice the moves act on the highlighted row. One press sends at most one request. While a move is being sent, and until a board read that STARTED after its answer arrives, every move action is disabled (the keys, the buttons and the palette agree), and a failed read says why. `x`, `m` and the `Shift` combinations were free in Planning (`board-actions.test.ts` checks them with the rest) |
| A move result: check its change again, close it without checking, dismiss it | none | Planning, only while a result of THIS board shows. The newest result is first, and a newer one never hides an unclear one. Each result has its own buttons. From the palette, `plan.resultCheck` and `plan.resultClose` act on the first result that can be checked, and `plan.resultDismiss` on the banner for an unknown result, else on the first result. `Esc` dismisses neither. Check and close act on the result's local change ID through `changes.check`/`changes.close`, so closing still asks Rust's warning first. No key is taken: a palette entry without a key is enough |
| Go to the project timeline | `Cmd+4` or `g` `t` | Global. Built (stories 5.1 to 5.3). `Cmd+1`, `g i` and `g a` go back to Issues |
| Go to the relation map (story 10.1) | `Cmd+5` or `g` `m` | Global |
| On the map: move it, zoom, fit; next or previous issue; next or previous link of the issue; group or project; next or previous issue of the rank strip | `←` `→` `↑` `↓` or `h` `l` `k` `j`; `=` / `-`; `0`; `.` / `,`; `]` / `[`; `s`; `n` / `Shift+N` | Map. The switches for blocker, parent and other links and for closed issues have no key (buttons and palette). `Enter`, `f`, `o`, `y`, `Shift+O`, `Shift+Y` and `r` work as in the list. The change screens' `a`, `p` and `c` act on the selected node. Their `s` and `l` do not work in the map context (`s` and `l` are the map's): they work from its details pane. `map-actions.test.ts` checks the list. See [map.md](map.md) |
| Open or fold the chosen lane of the map; go to the next hierarchy (story 10.3) | `Space`; `Shift+P` | Map. The chosen lane is the selected issue's, or the last lane header pressed. `Space` is a press key: a focused button takes it first, as in the list (`list.toggle` has no map context, so they do not collide). `Shift+P` goes Full tree, No subtasks, Blockers only, and round again; the choice is saved in `map.view`. It was the key of the layout dialog (story 10.2), which story 10.3 removed with `x` (unpin). Also a click on a lane header, a row of the sidebar's "Lanes" list, the header's tree button and the palette |
| Previous or next board column | `←` / `→` | Sprint |
| Next or previous card | `j` / `k` or `↓` / `↑` | Sprint |
| Move to column… (story 8.4) | `m` | Sprint. First the column, then Rust's list, then the person's choice; `changeStatus` is the only call that sends. `m` was free in Sprint (`board-actions.test.ts` checks it) |
| Scroll dates | `Shift+←` / `Shift+→` | Timeline |
| Relationships (`r`, "Open the parent / first child / first open blocker") and `Cmd+[` / `Cmd+]` | as in the list | Also in the timeline, only while its details pane is open (it has its own history). While the pane is open over the dates, its relationships take `j`, `k`, `Enter` and `Esc` one step at a time (context `relations`) |
| `o`, `Cmd+Shift+C`, the refresh of `Cmd+R` | as in the list | Act on the issue the pane shows while the details or relationships have the focus, else on the selected row, in both views |
| Zoom out or in | `-` / `=` | Timeline (NSH names the `=` key `plus`) |
| Go to today | `.` | Timeline |
| Scroll to selected issue's dates | `z` | Timeline |
| Show or hide all blocker lines | `b` | Timeline |
| Show only issues without dates | No key | Timeline (palette and button) |
| Make the name column wider or narrower, or reset it | No key | Timeline (palette and buttons for wider and narrower; a drag of the edge sets the width) |
| Filter timeline | `f` | Timeline |
| Next or previous issue | `j` / `k` or `↓` / `↑` | List. Not in the details pane: there the arrow keys, Page Up and Down, Home and End scroll it |
| Open issue details | `Enter` | List. Moves the focus to the details pane (only on an issue). |
| Collapse or expand group or tree row | `Space` | List |
| Expand row or go to first child; collapse row or go to parent | `→` / `←` | List (tree) |
| Switch between the tree and the grouped list | `t` | List |
| Group by status, assignee, reporter, epic, due date or label (story 7.5) | No key | List (palette and the sort menu). Shows the grouped list |
| Go to relationships (story 4.2) | `r` | List, details, relationships. Disabled when the issue has none |
| Next or previous relationship | `j` / `k` or `↓` / `↑` | Details (relationships): the context `relations`, which exists only while they have the focus. Repeats |
| Open relationship | `Enter` | Details (relationships) |
| Leave the relationships | `Esc` | Details (relationships). The next `Esc` is `details.back` |
| Go back, go forward | `Cmd+[` / `Cmd+]` | Global. Disabled with no step. macOS apps use these for back and forward; the list and details use neither |
| Open the parent, the first child, the first open blocker | none | List, details, relationships. Each is disabled if Rust has no such issue |
| Filter issues (story 4.3) | `f` | List. Opens the filter menu: choose the type, then its values. `Esc` clears the search text, goes back, then closes |
| Choose the shown fields (story 7.4) | `d` | List, Planning, Sprint. Opens the "Display" menu. `Return` checks or unchecks a field, and the menu stays open. `Esc` closes it |
| Show or hide the assignee, the due date, the labels, the pull requests (story 6.11) | No key | List, Planning, Sprint (palette and the menu) |
| Turn Group by person on or off (stories 7.6 and 7.7) | No key | Planning, Sprint (palette and the Display menu). Each keeps its own choice. While the rows of Planning are grouped, its four reorder actions are off |
| Turn Hide completed issues, or Hide completed epics, on or off (story 7.8) | No key | Planning (palette and the Display menu). Saved for each board |
| Choose a row of a move menu (story 7.10) | `1` to `9`, `0` for the tenth | Only in the "Move to…" and "Move to column…" menus (`layerOnly`, and `noHint`: the rows show the keys, not the hint bar). No repeat |
| Open in Jira | `o` | List, details, relationships. The shown issue when the details have the focus, the selected row when the list does |
| Copy issue key | `y`, `Cmd+Shift+C` | List, details, relationships. Same rule |
| Open pull request on GitHub | `Shift+O` | Same places and rule. It opens the first saved pull request (Rust orders them: open and draft first, then the newest). With none saved, the toast says so |
| Copy issue link | `Shift+Y` | Same places and rule. It copies the Jira address that "Open in Jira" opens (`Views.issueUrl`) |
| Close, cancel or go back | `Esc` | Current layer. In the details pane it goes back to the list (`details.back`; it comes after an open sequence, a layer and a search) |

`s` (status), `a` (assignee), `l` (labels), `p` (parent, "Set parent") and `c` (comment) belong to the change screens.
Do not use these as single keys for anything else. `a` can still be
the second key in `g` `a`. The one exception is the map (the user's decision, 2026-12-12): there `s`
switches between the group and the project and `l` pans right, and the change screens' `s` and `l` work
from the map's details pane.

Do not use shortcuts that macOS reserves. NSH rejects `Cmd+Q`, `Cmd+H`,
`Cmd+M` and `Ctrl+Cmd+F`. Keep the normal behavior of `Cmd+W`, `Cmd+,` and the
text editing shortcuts. Users cannot change shortcuts in the first release.

## Which action runs

1. Check the open sequence first. Then check the top dialog, the focused pane
   and global actions, in that order.
2. A dialog blocks list, details and global shortcuts. It can allow specific
   ones.
3. While the user types, single keys and sequences do not run. Use
   `when: "notEditing"`. `Cmd` shortcuts still run unless the text field needs
   them; when it does (Cmd+Enter in a multiline field), the action sets
   `when: "always"`. The search field and palette handle their own arrow keys,
   `Enter` and `Esc`.
4. `Esc` does one thing at a time: cancel the sequence, close the top layer,
   clear the search, then go back.
5. Two actions cannot use the same keys in the same context. A single-key
   shortcut also cannot be the start of a sequence there. A test checks the
   whole list for both problems.
6. A pane's shortcut can replace a global one only if the list says so.
7. Holding a key repeats movement only. It does not repeat other actions.
8. If an action is disabled, its shortcut does nothing. The palette shows it as
   disabled.

## Sequences

NSH has no key sequences, so we build them:

- `g` starts a sequence and shows the possible next keys right away.
- The next key must come within 1.5 seconds. Then the sequence ends.
- `Esc` cancels. The list check rejects `Esc` inside a sequence. A wrong plain key also cancels, and does not run its normal
  action. For example, `g` then `j` does not move the selection.
- A shortcut with `Cmd` cancels the sequence and runs normally. This covers every
  set of modifiers that includes `Cmd`, with any mix of `Ctrl`, `Option` and
  `Shift`.
- If every target of a sequence is disabled when its first key is pressed, the key
  does nothing and no sequence opens. If only some are disabled, the sequence
  opens, shows only the enabled ones, and a disabled target's key ends it and runs
  nothing.
- Moving focus, opening a dialog or leaving the window cancels the sequence.
- NSH has no event for every focus change. The shortcut code sees pane, layer,
  window and app changes. A control that can take focus within a pane, such as a
  text field, must call `cancelSequence` from its `onFocus`. The shared controls
  in `src/ui/` do this in one place, `FocusEnd` (`src/ui/focus-end.tsx`), which calls
  `controlFocused` (`src/shortcuts/focus.ts`), so that feature code does not have to.
  Every new focusable control in `src/ui/` must use `FocusEnd`.

In the temporary app, `g` added temporary bindings for the next key. This works
because NSH uses the newest matching binding that can run. The app removed
these bindings when the sequence ended. It blocked only wrong letters. Our
version must also block other plain keys. The probe (`probes/packaged/shortcuts.ts`)
adds 297 bindings for each `g` and removes them all when the sequence ends:

- Every plain key and `Shift` + key (120). `Space` and `Return` use
  `forFocus: true`. Without it, a focused button takes them first: it is pressed
  and the sequence stays open.
- `Cmd`, `Cmd+Shift` and `Cmd+Option` with every one of those keys, with
  `passThrough: true` (175). NSH rejects `Cmd+H`, `Cmd+M`, `Cmd+Q` and
  `Cmd+Option+H`, and the probe binds `Cmd+K` itself, so those are left out.
- `Esc` and the second key `i`.

Our code (`src/shortcuts/sequence.ts`) adds 854 bindings for each sequence, plus one
for each next key: 170 wrong plain keys (85 key names, with and without `Shift`),
683 keys with `Cmd` (86 key names in 8 modifier sets, minus the 5 that NSH rejects),
and `Esc`. It adds them in a few `bind` calls and removes them all when the
sequence ends.

**`passThrough` hands the key to the platform, not to an older app binding.** So
the real action list must end the sequence inside each of its own `Cmd`
handlers, as the probe's `Cmd+K` does. `Cmd+H`, `Cmd+M`, `Cmd+Q` and
`Cmd+Option+H` cannot cancel through a binding. A focus or lifecycle change
should end the sequence in those cases. That needs a real-window check. Not
covered: `Alt` and `Ctrl` keys without `Cmd`. In headless tests, a focused
`Scroll` did not take arrow, page, `End` or `Space` keys during a sequence.

**NSH's `Dialog` does not block `keymap.bind` bindings.** With a dialog open,
single keys, `g` and `Cmd+K` still ran in a headless test. Ignoring the key in a
handler is not enough: a binding that fires also consumes the key from the
dialog's own controls. What worked: the probe removes all its bindings while the
dialog is open and adds them again when it closes (an `effect` on the open
state). `Esc` then reaches the dialog. The real action list must do the same for
every layer that blocks actions.

## The palette and the help

Both are made from the one action list, and both are a layer above the panes
(`src/palette/layers.ts`). Only one is open at a time. The layer goes to
`bindShortcuts`, so the pane and global keys are unbound while it is open: only
the action that opened it still runs, which is how `Cmd+K` closes the palette.
The two actions are `palette.open` (`Cmd+K`) and `help.open` (`?`, written
`shift+/`); `src/layout/app-layout.tsx` adds them, so a window that is not an
`AppLayout` (onboarding) has neither.

- **The palette** lists every action except the ones that are only for the
  `dialog` context, and except its own `palette.open` (which the help does list).
  An action with no key is a row too. Each row shows the action's name on the left
  and its first key on the right. An action that cannot run now (another pane, or
  `enabled` false) is shown as disabled and cannot be chosen. Groups are the
  `group` of the list, with the saved context's groups first. `Command`'s own
  filter does the search: the action's name, its group and, in the help, its key
  text. A search that matches nothing shows one sentence.
- **The saved context.** The pane that had the focus when the layer opened is
  saved (`Layers.origin`). A layer takes the keyboard focus, not the layout's pane
  state, so that context is still the pane's when the palette opens the help from
  itself. When a row is chosen, `PaletteHost` closes the layer and runs the action
  once, a frame later: by then `bindShortcuts` has planned the pane's bindings
  again and NSH has given the focus back, so an action that moves the focus is
  not undone, and `Shortcuts.run` is the same path as a mouse press. So
  the action may not run twice, and it does not run if it became disabled or if
  its pane no longer has the focus. A comment in `src/palette/host.tsx` gives that
  order.
- **`Esc` does one thing at a time.** `Command` binds `Esc` itself: with a query
  it clears it, else it reports `onCancel`, and the palette closes. The dialog
  keeps `closeOnEscape`, which closes it when the search field does not have the
  focus. NSH's dialog gives the keyboard focus back to the control that had it
  when it goes.
- **The help** lists every action that has a key, grouped, with the saved
  context's groups first. It can be searched by the action's name, its group and
  its key text, as `Kbd` shows it (`⌘K`, `G I`) and as a screen reader says it
  (`G then I`). It runs nothing: a row pressed or chosen with Return does
  nothing. `Up`, `Down`, `Page Up` and `Page Down` scroll it.

## The find window (stories 6.1 and 6.2)

It is a third layer (`LayerId` `find`, `src/palette/layers.ts`), made with the palette's dialog
(`CommandDialog`, with a few optional props that the palette does not use). The layer allows only `find.open`, so `Cmd+F` closes the
window, and `Cmd+K`, `?` and the keys of the panes do nothing while it is open. The palette, the help and a menu are layers too, and
only one is open: with one of them open `Cmd+F` does nothing. Choosing "Find an issue" in the palette closes the palette and opens the
window a frame later, as any palette action runs. `Up`, `Down`, `Enter` and `Esc` are `Command`'s own: `Esc` clears the text first and
then closes. `Ctrl+N` and `Ctrl+P` are the `dialog` actions `find.next` and `find.previous`. The focus goes back to where it was
(NSH does that when the dialog closes). A chosen result opens a frame after the window closed.

## Keys that work from any app (story 6.9)

An action with `systemWide` gives its key to macOS (`GlobalShortcut` in `nsh/desktop`, Carbon hot keys, no permission asked),
not to `keymap`, so the key works while another app is in front. `src/shortcuts/system-wide.ts` registers it; `plan.ts` leaves it
out of the window's bindings. A press runs the action whatever pane or layer is open, if it is enabled. `check.ts` allows it only
as a `global` action with at most one keystroke that holds `mod`, `ctrl` or `alt`.

The one such action is "Find an issue from any app" (`find.anywhere`, `Ctrl+Option+J`, no hint). It brings the main window to the
front (`WindowRef.focus()`, which activates the app and restores a minimized window) and opens the find window. It never closes find.
It is in the palette and the help. The key can be changed in Settings like any other: a change gives back the old key and takes the
new one. If macOS refuses a key (another app holds it), the row in Settings says so (`Shortcuts.refused`). The key works only while
the main window is open (shown, hidden behind other apps or minimized): closing the window removes its content, and with it the key.

macOS Spotlight cannot be used instead: NSH 0.8.0 drops the press on a Spotlight result (`nsh-platform-apple` `handoff.rs` continues
only its own activity and web links).

## The change screens (stories 8.1 to 8.3, 8.5 and 8.12)

The code is in `src/changes/`. The status menu, the assignee menu, the label menu, the parent menu, the comment editor, the list of open changes and the
"close without checking" question are NSH `Dialog`s. All of them are ONE layer (`{ id: "changes", allow: ["changes.post", "changes.escape"] }`, `changes-state.ts`), which
`IssuesApp` puts before the view's own layer in `AppLayout`'s `layer` prop (the palette and help come first). While one is open the pane and global keys
are removed, so typing in a search field or in the comment only types. A focused list
(`Command`) has its own Esc: it clears its search text, then closes its menu. Everywhere else Esc is `changes.escape`, because a dialog never
hears Esc while its text field has the focus. It does one step: a question says no, the editor saves the draft and closes, another screen closes.
The action is `layerOnly` (it has no key without the layer, and the palette and the help leave it out) and `when: "always"`. While an input
method composes text, macOS gives it every key, so its own Esc never closes anything. A press on the backdrop is one cancel. The focus goes back to where it was when NSH closes the dialog (not checked by a person in a real window). The buttons in the details
pane (`Change the status`, `Change the assignee`, `Change the labels`, `Write a comment`, `Set parent`) run the same actions by ID.
In the label menu a checked row is on the issue and choosing it removes that label; another row adds it. A choice
is sent at once, one label each time. In the parent menu (story 8.12) the parent now has a tick and cannot be chosen; "No parent"
clears it. For a subtask or an issue whose level is not known, the action still opens the menu, which shows Rust's reason and no
rows: the action list has no "disabled with a reason" state, and a disabled action would say nothing.

**After a send that did not end done** (refused, not sent, unclear or a failed call), the status, assignee, label, parent
and column menus send nothing more until they are opened again (also when the answer comes late), and say so. NSH puts the highlight back on the first
row, so a second `Return` would otherwise choose another change (`second-return.test.tsx`).

**Focus in a list with no search field.** `ChoiceList` gives such a list the focus itself when `autoFocus` is set,
one frame after it appears: NSH's `Command` only focuses a search field, and in a real window a dialog or popup takes
the focus on its first frame. Without this, the arrows and `Return` do nothing in the status, column, move, board,
project, filter and Display menus. Headless tests cannot see the frame: run `native/menu-keyboard.test.tsx` after a change
to a menu's focus. No person has checked it by hand.

## The layer of the sort and filter menus (story 4.3)

The menus are NSH `Popover`s, and NSH popups do not block `keymap.bind` (see above). So `list-filter-state.ts` makes a layer
(`{ id: "list-menu", allow: [...] }`) while a menu is open, and `AppLayout` takes it as its `layer` prop. The palette and the
help come before it, so `Cmd+K` does nothing while a menu is open. The layer removes the
app's bindings, so typing `j`, `g` or `f` in the search field types text and runs nothing. The sort actions and "Clear filters"
are on the allow list, so the menu rows run them through `shortcuts.run`. The "Display" menu makes the same kind of layer
(`fields/display-state.ts`), which allows the three "Show or hide" actions. `Esc` is the popup's: `closeOnEscape` is off and
`filter-menu.tsx` closes one thing at a time. Whether one Escape can reach both the search field and the popover is not known: `filter-menu.tsx` counts one key press once.

## Hints

| Place | What it shows |
| --- | --- |
| Command palette | Shortcut on the right of each action |
| Menus and context menus | Shortcut on the right |
| Tooltips | Action name and shortcut, on hover. On macOS the keyboard focus shows none |
| Hint bar | Up to five useful actions for the focused pane, plus `?` |
| After `g` | The possible next keys and what they do |
| Help (`?`) | All shortcuts, grouped and searchable, with the current context first |
| Hint bar's right end | A `?` that opens the help, whenever the bar shows |
| Empty screens | The shortcut for the suggested action |

- The hint bar is at the bottom of the window. It changes with focus and shows
  only actions that can run. People can click its hints. They can also hide the
  bar, and the app remembers that choice. Hints elsewhere stay visible. At
  narrow widths, show fewer hints instead of shortening their text.
- Each `keys` entry is one keystroke or sequence. Show one key box for each
  keystroke. Show `Cmd+K` as one box, `⌘K`. Show `g i` as two boxes, `G` and
  `I`.
- Use one `Kbd` component in `src/ui/`. Boxes are 18 points high and at least 18
  wide. Use 11-point text, `rounded`, `border-input`, `bg-muted` and
  `text-muted-foreground`.
- Use `keymap.label` for keystrokes with modifiers. Show plain letters in
  capitals. Show `shift+/` as `?`, because NSH shows it as `⇧/`.
- Where NSH components support it, add the shortcut to the accessible
  description. The accessible name is still the action's name.

## Tests

These tests exist for what is built, and they run in the gate:

| Area | Cases |
| --- | --- |
| Action list | Unique IDs; valid keys; no conflicts; every action is in the palette |
| Palette | Every action that is not for a dialog, also with no key; the disabled rows; one run per choice, in the pane that had the focus; the focus back; the `Esc` order; typing; `Cmd+K` while it is open; the help opened from it |
| Help | Only actions with a key; the groups of the saved context first; the search by name, group and key text; no matches; the keyboard scroll; nothing runs |
| Hints | All places show the same keys as the list. Changing a key in a test changes them all |
| Same result | The keyboard, mouse and palette run the same action |
| Typing | Single keys and sequences type text. `Cmd+K` still works |
| Sequences | Correct key, wrong letter, wrong non-letter, timeout, `Esc`, `Cmd` shortcut, focus change |
| After a sequence | Single keys work again |
| Context | Pane, dialog, disabled action, `Esc` order, key repeat |

Use `app.keyboard.press(...)` and a test clock for timeouts. The test driver
cannot hold a key, so the repeat setting is tested on the options that are
passed to the binding (`src/shortcuts/plan.test.ts`). Also test changed
shortcuts in a macOS window, using the interaction check in
[verification.md](verification.md). `nsh test --target macos` runs these tests
without taking keyboard focus. Use real delays there: we tested it without the
test clock. Headless tests do not cover macOS menus or other keyboard layouts.
Check those in the running app when they change.
