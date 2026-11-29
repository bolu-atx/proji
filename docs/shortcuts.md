# Shortcuts

Shortcuts are a core part of proji. Every user action can be run from the
keyboard, and the app shows people which keys to use.

**Status:** the action list is not built yet. On 2026-11-28, a temporary app
tested single keys, `Cmd` keys, `g` sequences and key hints. Its tests passed
headless and in a macOS window. Its code is not in this repo. Story 1.3 adds
`probes/packaged/shortcuts.ts`, which tests sequences again with `keymap.bind`:
wrong letters and non-letters, timeout, `Esc`, `Cmd` keys, focus, dialogs and
leaving the app. The headless tests pass. The real-window checks are manual. The user
reported on 2026-11-29 that story 1.3 is okay.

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
| `context` | Where it works: global, list, planning, sprint, timeline, details or dialog |
| `enabled` | Whether it can run now |
| `run` | The code that the keyboard, mouse and palette all call |

- Only the shortcut code calls `keymap.bind`. Feature code does not.
- Components find a shortcut by action ID. Do not type shortcut text by hand.
- An action that depends on the selected issue uses its issue ID, not its row
  number.
- An action without a shortcut must still be in the palette.
- Ordinary text editing, `Tab`, and `Enter` or `Space` on a focused control
  keep their normal behavior. They do not need an entry in the list.

## Default keys

Add each shortcut with the feature that needs it. View keys do
nothing until that view exists. Tree, relationship, "Open in
Jira" and "Copy issue key" shortcuts also work in the timeline, except `t`.

| Action | Keys | Context |
| --- | --- | --- |
| Go to Issues, Planning, Sprint or Gantt | `Cmd+1` to `Cmd+4` | Global |
| Show or hide sidebar | `Cmd+\` | Global |
| Open command palette | `Cmd+K` | Global |
| Show keyboard shortcuts | `?` | Global |
| Search issues | `/` | Global |
| Refresh | `Cmd+R` | Global |
| Go to My Issues | `g` `i` | Global |
| Go to All Issues | `g` `a` | Global |
| Go to a project | `g` `p`, then choose one | Global |
| Go to the project timeline | `Cmd+4` or `g` `t` | Global |
| Previous or next board column | `←` / `→` | Sprint |
| Next or previous card | `j` / `k` or `↓` / `↑` | Sprint |
| Scroll dates | `Shift+←` / `Shift+→` | Timeline |
| Zoom out or in | `-` / `=` | Timeline |
| Go to today | `.` | Timeline |
| Scroll to selected issue's dates | `z` | Timeline |
| Show or hide all blocker lines | `b` | Timeline |
| Filter timeline | `f` | Timeline |
| Next or previous issue | `j` / `k` or `↓` / `↑` | List |
| Open issue details | `Enter` | List |
| Collapse or expand group or tree row | `Space` | List |
| Expand row or go to first child; collapse row or go to parent | `→` / `←` | List (tree) |
| Switch between tree and status layouts | `t` | List |
| Go to relationships | `r` | List, details |
| Next or previous relationship | `j` / `k` or `↓` / `↑` | Details (relationships) |
| Open relationship | `Enter` | Details (relationships) |
| Filter | `f` | List |
| Open in Jira | `o` | List, details |
| Copy issue key | `Cmd+Shift+C` | List, details |
| Close, cancel or go back | `Esc` | Current layer |

Save `s` (status), `a` (assignee) and `c` (comment) for the later write
features. Do not use these as single keys for anything else. `a` can still be
the second key in `g` `a`.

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
   them. The search field and palette handle their own arrow keys, `Enter` and
   `Esc`.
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
- `Esc` cancels. A wrong plain key also cancels, and does not run its normal
  action. For example, `g` then `j` does not move the selection.
- A shortcut with `Cmd` cancels the sequence and runs normally.
- Moving focus, opening a dialog or leaving the window cancels the sequence.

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

## Hints

| Place | What it shows |
| --- | --- |
| Command palette | Shortcut on the right of each action |
| Menus and context menus | Shortcut on the right |
| Tooltips | Action name and shortcut, on hover and keyboard focus |
| Hint bar | Up to five useful actions for the focused pane, plus `?` |
| After `g` | The possible next keys and what they do |
| Help (`?`) | All shortcuts, grouped and searchable, with the current context first |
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

These tests do not exist yet. Add them when the shortcut code is built:

| Area | Cases |
| --- | --- |
| Action list | Unique IDs; valid keys; no conflicts; every action is in the palette |
| Hints | All places show the same keys as the list. Changing a key in a test changes them all |
| Same result | The keyboard, mouse and palette run the same action |
| Typing | Single keys and sequences type text. `Cmd+K` still works |
| Sequences | Correct key, wrong letter, wrong non-letter, timeout, `Esc`, `Cmd` shortcut, focus change |
| After a sequence | Single keys work again |
| Context | Pane, dialog, disabled action, `Esc` order, key repeat |

Use `app.keyboard.press(...)` and a test clock for timeouts. Also test changed
shortcuts in a macOS window, using the interaction check in
[verification.md](verification.md). `nsh test --target macos` runs these tests
without taking keyboard focus. Use real delays there: we tested it without the
test clock. Headless tests do not cover macOS menus or other keyboard layouts.
Check those in the running app when they change.
