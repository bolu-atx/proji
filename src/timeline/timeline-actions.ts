// The actions of the project timeline for the one action list (docs/shortcuts.md). No NSH calls: the state
// gives the functions, so a test can check the list with stand-ins. The tree, details and issue actions are not here:
// they are the list's actions, and they also work in the `timeline` context (`issues/issue-actions.ts`).

import type { Action } from "../shortcuts/action";

/** What the actions do. `timeline-state.ts` makes the real ones. */
export interface TimelineControls {
  panEarlier(): void;
  panLater(): void;
  zoomIn(): void;
  zoomOut(): void;
  today(): void;
  toSelected(): void;
  toggleBlockers(): void;
  toggleNoDates(): void;
  nameWider(): void;
  nameNarrower(): void;
  resetNames(): void;
  /** Whether an issue is selected. */
  hasIssue(): boolean;
}

/** The timeline's actions. Moving the dates repeats, and beats a focused list. */
export function timelineActions(timeline: TimelineControls): Action[] {
  const pan = (id: string, label: string, keys: string[], run: () => void): Action => ({
    id,
    label,
    group: "Timeline",
    keys,
    contexts: ["timeline"],
    repeat: true,
    overFocused: true,
    run,
  });
  const plain = (id: string, label: string, keys: string[], run: () => void, enabled?: () => boolean): Action => ({
    id,
    label,
    group: "Timeline",
    keys,
    contexts: ["timeline"],
    overFocused: true,
    ...(enabled === undefined ? {} : { enabled }),
    run,
  });
  return [
    pan("timeline.pan.earlier", "Scroll to earlier dates", ["shift+left"], () => timeline.panEarlier()),
    pan("timeline.pan.later", "Scroll to later dates", ["shift+right"], () => timeline.panLater()),
    plain("timeline.zoom.out", "Zoom out", ["minus"], () => timeline.zoomOut()),
    plain("timeline.zoom.in", "Zoom in", ["plus"], () => timeline.zoomIn()),
    plain("timeline.today", "Go to today", ["."], () => timeline.today()),
    plain("timeline.toSelected", "Scroll to the selected issue's dates", ["z"], () => timeline.toSelected(), () => timeline.hasIssue()),
    plain("timeline.blockers", "Show or hide all blocker lines", ["b"], () => timeline.toggleBlockers()),
    plain("timeline.noDates", "Show only issues without dates", [], () => timeline.toggleNoDates()),
    plain("timeline.names.wider", "Make the name column wider", [], () => timeline.nameWider()),
    plain("timeline.names.narrower", "Make the name column narrower", [], () => timeline.nameNarrower()),
    plain("timeline.names.reset", "Reset the name column width", [], () => timeline.resetNames()),
  ];
}
