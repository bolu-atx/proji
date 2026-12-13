// The actions of the change screens for the one action list (stories 8.1 to 8.3). Every one works from the keyboard, the mouse (a button runs it by
// its ID) and the palette. No NSH calls: the controller gives the functions, so a test can check the list with stand-ins.
//
// Keys: `s`, `a`, `c`, `l` and `p` (story 8.12) were free in every context where they work (the list, planning, sprint, timeline, details and relations): see the
// check in `changes-actions.test.ts`. `g a` and `g s` are sequences that start with `g`: a first key `g` opens a sequence, and `a` or `s` as a second
// key belongs to it, so a single `a` or `s` does not clash. The screens have no other keys of their own: Esc and the choice keys are the dialogs' and the lists'.
// "Post the comment" (Cmd+Enter) is a GLOBAL action that the change layer allows (`changes-state.ts`, `CHANGES_LAYER`), because `find.searchJira` has Cmd+Enter as a
// `dialog` action and the checks refuse two actions with the same key in one context. It is enabled only while the editor is open.

import type { Action } from "../shortcuts/action";

/** Where the issue actions work. They act on the same issue as "Open in Jira". */
const ISSUE_CONTEXTS = ["list", "timeline", "planning", "sprint", "details", "relations"] as const;
/** Assignee, parent and comment also work on the relation map's selected node (story 10.1). */
const WITH_MAP = [...ISSUE_CONTEXTS, "map"] as const;

/** What the actions do. `changes-state.ts` makes the real ones. */
export interface ChangeControls {
  openStatus(): void;
  openAssignee(): void;
  openLabels(): void;
  openParent(): void;
  openComment(): void;
  openList(): void;
  /** Whether an issue is there to act on (it is saved and has a key). */
  hasTarget(): boolean;
  /** Whether the comment editor is open. */
  commentOpen(): boolean;
  /** Whether a post can start now. */
  canPost(): boolean;
  post(): void;
  /** A change screen or its question is open. */
  screenOpen(): boolean;
  /** Esc: one step of the open screen (a question says no, the editor saves its draft first, a menu closes). */
  escape(): void;
  check(): void;
  askClose(): void;
  dismiss(): void;
  cancel(): void;
  canCancel(): boolean;
  canCheck(): boolean;
  canClose(): boolean;
  canDismiss(): boolean;
}

/** The actions. */
export function changeActions(changes: ChangeControls): Action[] {
  return [
    { id: "changes.status", label: "Change the status", group: "Changes", keys: ["s"], contexts: ISSUE_CONTEXTS, enabled: () => changes.hasTarget(), run: () => changes.openStatus() },
    { id: "changes.assignee", label: "Change the assignee", group: "Changes", keys: ["a"], contexts: WITH_MAP, enabled: () => changes.hasTarget(), run: () => changes.openAssignee() },
    { id: "changes.labels", label: "Change the labels", group: "Changes", keys: ["l"], contexts: ISSUE_CONTEXTS, enabled: () => changes.hasTarget(), run: () => changes.openLabels() },
    { id: "changes.parent", label: "Set parent", group: "Changes", keys: ["p"], contexts: WITH_MAP, enabled: () => changes.hasTarget(), run: () => changes.openParent() },
    { id: "changes.comment", label: "Write a comment", group: "Changes", keys: ["c"], contexts: WITH_MAP, enabled: () => changes.hasTarget(), run: () => changes.openComment() },
    // The list of open changes works from every view: an issue that is not on screen can be found from it.
    { id: "changes.list", label: "Show the open changes", group: "Changes", keys: [], contexts: ["global"], run: () => changes.openList() },
    // Cmd+Enter posts. It fires while the editor's text field has the focus (`when: "always"`):
    // a multi-line field uses Cmd+Enter itself, so NSH's default binding stays out of the way while
    // typing (`overFocused` alone only beats the keys of a focused component, not text editing).
    // A plain Return still makes a line break.
    {
      id: "changes.post",
      label: "Post the comment",
      group: "Changes",
      keys: ["mod+enter"],
      contexts: ["global"],
      overFocused: true,
      when: "always",
      enabled: () => changes.commentOpen() && changes.canPost(),
      run: () => changes.post(),
    },
    // Esc closes the top change screen, one step at a time. A dialog never hears Esc while its text field has the focus, so the layer has the key.
    // A focused list (`Command`) keeps its own Esc, which clears its search text first: so no `overFocused`.
    { id: "changes.escape", label: "Close the open screen", group: "Changes", keys: ["escape"], contexts: ["global"], when: "always", layerOnly: true, enabled: () => changes.screenOpen(), run: () => changes.escape() },
    { id: "changes.cancel", label: "Cancel the change before it is sent", group: "Changes", keys: [], contexts: [...ISSUE_CONTEXTS], enabled: () => changes.canCancel(), run: () => changes.cancel() },
    { id: "changes.check", label: "Check the change again", group: "Changes", keys: [], contexts: [...ISSUE_CONTEXTS], enabled: () => changes.canCheck(), run: () => changes.check() },
    { id: "changes.close", label: "Close the change without checking", group: "Changes", keys: [], contexts: [...ISSUE_CONTEXTS], enabled: () => changes.canClose(), run: () => changes.askClose() },
    { id: "changes.dismiss", label: "Dismiss the message of a change", group: "Changes", keys: [], contexts: [...ISSUE_CONTEXTS], enabled: () => changes.canDismiss(), run: () => changes.dismiss() },
  ];
}
