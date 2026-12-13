# Design

The app should look modern, quiet and precise. Follow Linear for layout,
density and keyboard use. Follow shadcn/ui for tokens and component style. Use
our own name, icons and colors. Do not use Linear's logo, icons or other
assets.

**Works today (story 2.2):** the colors and radius in [`theme.json`](../theme.json),
the app layout (`src/layout/`), the shared components in `src/ui/` (button, icon
button, icon, rail item, pane group, title bar, empty state, `Kbd`), the setup screen (`src/setup/`), the first-run onboarding screen (`src/onboarding/`, shown by `src/start/start-app.tsx`) and Inter.
The coordinator has looked at some of the pictures from the native tests. Most checks by a person in a real
window are not done. The issue list, the sidebar and a details summary exist since stories 2.5 and 2.6 (`src/issues/`, with Lucide
status icons in `src/ui/status-icon.tsx`); `native/screenshots.test.tsx` takes pictures of every main state. The full
details, Planning, Sprint, Gantt, the find window and Settings exist too.

## Principles

1. **Content first.** Issue titles stand out most. Keys, dates and labels are
   quieter.
2. **Neutral surfaces.** Indigo is for primary actions, focus and done status.
   Other status colors also have a meaning. Do not use color as decoration.
3. **Borders before shadows.** Separate panes with 1pt borders. Only floating
   items, such as menus, dialogs and the command palette, have large shadows.
   Do not put cards inside cards. Do not use gradients.
4. **Dense, not cramped.** Use small text with clear alignment and spacing.
5. **The keyboard is always visible.** Focus and selection are easy to see and
   look different from each other.

## Tokens

`theme.json` uses shadcn's token names. All values must be inside `cssVars`.
The app follows the system's light or dark setting.

| Use | Token |
| --- | --- |
| Main area and detail pane | `background` |
| Sidebar | `sidebar`; selected item: `sidebar-accent` |
| Group header | `muted` |
| Selected row | `accent` |
| Hovered row | `accent` at 50% |
| Main and secondary text | `foreground`, `muted-foreground` |
| Pane and divider lines | `border` |
| Label and input outlines | `input`. `border` disappears on a selected row |
| Focus outline | `ring`; in the sidebar: `sidebar-ring` |
| Menus, dialogs and command palette | `popover` |
| Main action | `primary` |
| Status icons | `status-todo`, `status-progress`, `status-done` |
| Messages | `warning`, `success`, `destructive` |
| The request light | `success`, `caution`, `destructive`. `caution` is yellow, and only the middle lamp uses it (`warning` is too much like red in the light theme). On 2026-12-01 all three had at least 3:1 with `sidebar` and `sidebar-accent` in both themes |
| A person's circle | `avatar-1` to `avatar-6`, with `primary-foreground` initials. The same in both themes |

- Do not put hex colors or Tailwind palette colors, such as `bg-zinc-900`, in
  components. Add a token only when it has a new meaning. Set it in both themes.
- Text needs a contrast of at least 4.5:1 with its background. Status icons and
  focus outlines need 3:1. On 2026-11-28, we calculated 32 color pairs in each
  theme. All passed. Check again when you change a color. The 50% hover color
  was not checked.
- Choose the status icon from Jira's status category (to do, in progress or
  done). Status names can differ between projects, so show the name from Jira.
  Never use color alone to show status.

## Type

Use Inter 4.1: the Regular, Medium and SemiBold static files in `assets/fonts/`,
with their license. `src/ui/fonts.ts` imports them, which registers the family
"Inter" before the first frame, and `theme.json` sets `font-sans` to
`Inter, sans-serif`. Add a weight there when a style first needs it. Whether
macOS picks the right file for `font-medium` and `font-semibold` is a manual
check in the packaged app.

| Use | Size and weight |
| --- | --- |
| Issue title in details | 18, semibold |
| Rows, navigation and body text | 13, regular; body line height is 20 |
| Group headers, view title and selected navigation | 13, medium |
| Buttons and sidebar section names | 12, medium |
| Keys, dates, counts and property names | 12, regular |
| Labels and key hints | 11, regular |
| Initials in a person's circle | 9, semibold. The name is always beside them |

Use sentence case. Use `tabular-nums` for keys, dates and counts. Shorten list
titles to one line with `truncate`. NSH does not support `numberOfLines` on
`Text`.

## Layout

```
┌─────────┬──────────────────────┬────────────┐
│ Sidebar │ View header          │ Details    │
│ 224     │ Group header         │ 320        │
│         │ Issue rows           │            │
│ Sync    │ (uses the rest)      │            │
├─────────┴──────────────────────┴────────────┤
│ Hint bar                                    │
└─────────────────────────────────────────────┘
```

| Item | Size in points |
| --- | --- |
| Smallest window | 1000 x 640 |
| View header | 44 high |
| Group header | 32 high |
| Issue row | 36 high |
| Sidebar item, property row or button | 28 high |
| Hint bar | 28 high |
| Label | 20 high, fully rounded |
| Icons | 14 in rows, 20 in the app rail, 16 elsewhere |

- Use 2, 4, 8, 12, 16, 24 and 32 for spacing. View content has 16 on each side.
  The sidebar has 8. A view header narrower than 560 has 8 on each side and
  less space between its parts, so that its buttons and texts fit.
- Use `rounded-md` for controls. Issue rows use the full width and have no
  rounded corners.
- Panes can be resized by mouse (drag the divider) and by keyboard (the
  "Make the pane wider" and "narrower" actions). The sizes above are their
  starting widths. The sidebar is at least 180 wide and the details pane at least
  280, with no fixed maximum: each may grow as far as the window allows. The main
  area keeps at least 320 whatever the window or the panes do. The
  widths a person chose are kept. What shows is fitted to the window: the
  sidebar gives way first (down to 180), then the details pane (down to 280),
  because the sidebar is navigation that reads fine narrow and the details pane
  holds the issue text. The chosen widths come back when there is room.
  `Cmd+Shift+\` hides or shows the details pane, saved for each view; opening an
  issue's details shows it again. The sidebar width is saved too (one for all views); the palette action "Reset the sidebar width" puts back 224.
- A column or lane edge that a person drags (the Gantt names, the Sprint lanes, `src/ui/resize-edge.tsx`) looks like a pane divider: a 1 point `border` line
  in an 8 point band, `input` while hovered, `ring` while dragged, with an accessible name. A double click puts back the first width. Long titles show whole
  in a tooltip (`src/ui/text-tooltip.tsx`).
  `src/layout/sizes.ts` holds these numbers.
- An app rail, 64 points wide, sits to the left of the sidebar. See
  [views.md](views.md). The sketch above does not show it. `Cmd+\` hides the
  sidebar.
- The project timeline has its own layout. See [timeline.md](timeline.md). Draw
  bars with the status tokens. Show calculated ranges as thin outlines so they
  look different from real dates.
- The list has a tree and a grouped layout. See
  [relationships.md](relationships.md). In the tree, show the arrow and status
  icon before the key. Indent by 20 for each level.
- A group header has a status icon only when the list is grouped by status. The
  sort menu also chooses the grouping while the grouped layout shows.
- In the grouped layout, each row shows the key, status icon, title, parent key,
  labels and date, in that order. Both layouts can show child counts or blocker
  markers after the title. In the list, the markers sit between the labels and the
  date, so that they line up from row to row. The key and date have fixed widths, except in a narrow list (below). The title uses the remaining space. Hide
  labels before the title becomes too short to read. Below 560 the rows also have the header's
  narrow spacing, and the key, the markers and the date take only the room they need, so that a row with markers, a
  warning or a deep indent keeps a title and its date.
- The pull request marker (story 6.11) is the first marker of the slot: our own glyph (`assets/icons/pull-request.svg`,
  not any host's logo) colored by Jira's overall state with theme tokens: `success` open, `primary` merged,
  `destructive` declined, `muted-foreground` another state or "not known". The count shows only when it is above 1.
  Rust writes the tooltip and the accessible name, and the row's name adds them while the marker is chosen, so color
  is never the only sign. It shows in Issues rows (tree and groups), Planning rows, Sprint cards and the map's card;
  on a map node with a label it is a dot of the same color at the bottom right.
- Hide the system title bar. Use NSH's `TitleBar` to make room for the macOS
  window buttons. Never put a padding class on it: that replaces the room. Put
  the padding on a view inside it. `native/title-bar.test.tsx` checks this. The probe in `probes/packaged` does this with
  `titleBar={{ style: "hidden", height: 36 }}`. The user reported on 2026-11-29
  that story 1.3 is okay. There are no notes for each step (dragging, window
  buttons and full screen are on its checklist). The app uses the same title bar
  and also sets `minSize` to 1000x640. It spans the window and holds the sidebar
  button, the project and the signed-in person ([views.md](views.md#title-bar)).
  Headless tests check its layout. On 2026-11-30 the user saw the sidebar button
  over the window buttons in the app. `native/title-bar.test.tsx` (not in the
  gate) checks this. It passed on `a504d65`. Dragging, full screen and the minimum size are not checked in the
  app yet.
- Keep surfaces solid. Do not use blurred or see-through sidebars.

## Components

NSH's `nsh/base` components handle behavior, focus and accessibility, but most
have no style. Build shadcn-style versions in `src/ui/`:

- Feature code imports components from `src/ui/`, not from `nsh/base`.
- Story 2.2 builds the components that M2 needs. After that, create a component
  when a story first needs it. Do not build a full library in advance.
- Buttons have four variants: primary, outline, ghost and destructive. Use only
  one primary button in each area.
- Use `Command` inside a `Dialog` for `Cmd+K`.
- Show every key with the `Kbd` component. See [shortcuts.md](shortcuts.md) for
  its style and where hints appear.
- Use Lucide icons as SVG files, colored with tokens. Add only the icons we
  use, and include their license. Keep them in one `Icon` component. Do not use
  emoji or text as icons. Use SVGs for status icons too: in our screenshots, a
  small filled circle made from a `View` looked like an octagon.
- `shadcn-nsh` is a community project that copies styled components into an
  app. We have not reviewed its code or license. Do not add it without
  approval.

## States

| State | Style |
| --- | --- |
| Hover | Half-strength `accent`. No movement or size change |
| Selected | Full `accent`. Stays visible when focus moves to another pane |
| Keyboard focus | `focus-visible:outline-2 focus-visible:outline-ring` |
| Disabled | Lower opacity. Explain why if it is not clear |
| Loading | Keep cached content visible. Use placeholders only when there is none |
| Empty | One short sentence and one useful action |
| Error or stale | Keep cached content. Show the problem and last sync time in the sidebar |

- **Use `outline-*` for focus, not `ring-*`.** In our macOS screenshots,
  `outline-2` appeared in both themes, but `ring-2` did not. NSH drew those
  images inside the app, so this does not prove that rings fail on screen. We
  tested outlines that were always on. Story 2.2 uses `focus-visible:outline-2`
  on every control and on the panes, and `native/focus-visible.native.tsx`
  checks it in a macOS window. That check has not been run yet.
- Keep selection on the same issue ID after a refresh.
- The details pane (story 4.1): the issue's key, title and status show at once from the row. Below them: a state line
  (a small progress line, Rust's sentence for the last refresh with a warning icon, when the details were fetched), the
  properties (`Unknown` in `muted-foreground` for one that Jira did not send), the description, then the comments (author in
  medium weight, date in `muted-foreground`, a top border between comments). A failed refresh never hides saved details. The
  texts use the one rich text component: 13 on a 20 line, headings semibold, no images, math, alerts or raw HTML. The pane is a
  focusable `List` with the focus outline of the panes. Scroll position: kept for a refresh, top for a new issue. Tokens used:
  `foreground`, `muted-foreground`, `border`, `warning`, `ring`, `status-*`, `destructive`, `avatar-*`.
  Back, forward, open and copy are icon buttons. The four change buttons have an icon and one word (`Button`'s `text`), in two
  rows of two.
  Each tooltip has the full name and the shortcut, if there is one. The status, the priority, people and comment
  authors have a mark (`src/ui/mark.tsx`) beside the words, never in their place. Rust chooses it
  (`detail_view/marks.rs`): the status category, the priority's place in the site's order (an unknown one is dashed), or a
  circle of 20 with initials, in a color from the account ID. Nobody (a person icon in a dashed circle) and an unknown
  person (a question mark) never have initials. No picture is loaded from Jira. Details saved before this have no status
  category or priority ID, so they show the unknown marks until a refresh. A pending "done" keeps the earlier mark, as in
  the header, until Jira confirms it. A name with no letter or digit has a person icon in the colored circle.
- The relationships (story 4.2) are rows of the same list, after the properties and before the description (the
  mockups do not show the details pane). A section has a medium-weight title (and a done count with a tooltip, a muted summary
  line, a warning line with an icon for a loop). An entry is a row of 28 points or more: the status icon, the key in
  `muted-foreground`, the title (one line, shortened), then a muted line with the status name and, for a blocker, the state in
  words (`Open`, `Done`, `Not known whether it is done`) in `foreground`, then the lines for an issue that is not saved. The
  cursor is `bg-accent` plus a 2 point `primary` bar at the left edge, so colour is not the only sign. Group titles of "Other
  links" are small, medium weight, `muted-foreground`. Back and Forward are outline buttons next to "Open in Jira", disabled
  without a step. Tokens: `accent`, `primary`, `muted-foreground`, `foreground`, `warning`, `status-*`.
- Pull requests (story 4.6, `src/issues/details-pulls.tsx`) come after the relationships and before the description:
  a medium-weight title (`2 pull requests`, Rust's words), then one row per pull request: the state as a small bordered
  word (`Open` in `success`, `Merged` in `primary`, `Declined` in `destructive`, `Draft` and `Unknown` in
  `muted-foreground`), the title on one line, and a muted line with the repository, the number and the update date.
  A row is a link button with the pane's hover and focus look; it opens the page on GitHub. No section when there are
  none. Rust's sentence when they could not be read. No avatar is shown.
- Toasts (story 8.11, `src/toasts/`) say what an action did. They are the only place for that message: there is no notice
  row in the views. One stack for the window, at the bottom right, 360 points wide, over every view. A toast has a title
  when it is about a change (the issue key and what the change asks for: `APP-12 → In Progress`, Rust's names), then Rust's
  sentence. It closes by itself after 4 seconds when the change was taken. It stays, with a warning icon and a close button,
  when something went wrong or the result is not known. The pointer on the stack stops the timers. A swipe dismisses a
  toast. Escape does not: it stays with the menus and the views. The screen reader reads each toast once. It fades in and
  out in 150 ms. Tokens: `popover`, `border`, `foreground`, `muted-foreground`, `success`, `warning`.
- Do not hide important actions until hover. Icon-only buttons need a tooltip
  and an accessible name. The tooltip includes the shortcut, if there is one.

## Motion

Moving through the list is instant: do not animate selection or scrolling.
Small color and opacity changes take 100 to 150 ms. Menus and dialogs can fade
for up to 150 ms. Do not use bounce effects. Turn off non-essential motion when
the system asks for reduced motion.

## Review

The [mockups](mockups/) show the approved look. Follow the visual check in
[verification.md](verification.md) at 1280x800 and
1000x640, in light and dark. Ask:

- Are issue titles the first thing you notice?
- Is the tree easy to follow, and do labels and dates line up at every level?
- Can you tell group headers, hovered rows, selected rows and focus apart?
- Do columns line up, and do long titles shorten cleanly?
- Are the right shortcut hints visible without competing with the content?
- Are labels and borders visible on selected rows?
- Does every strong color have a meaning?
