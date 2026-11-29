// The Issues view in its window: one `Session` for the window, the layout, the actions, and the
// setup check. `App.tsx` and the test app both use it: they differ only in how the session opens.
//
// Startup (docs/architecture.md): the store opens and the saved issues show without waiting for
// the network or for the setup check. Then `startSyncing` starts Rust's schedule: the launch sync
// (full if one is due, else a delta), then deltas and full syncs by themselves. The sync checks the settings and the token itself. The setup check
// runs only when Rust says a setup problem is in the way (`attention.setup`: no or bad settings, no
// or bad token) and there are no saved issues to show, or when the person asks. So the settings are not checked twice at startup.

import { computed, effect, untracked } from "nsh";
import type { Report } from "jira";

import { AppLayout } from "../layout/app-layout";
import type { RailView } from "../layout/rail";
import { createSetupCheck } from "../setup/setup-state";
import { IssueDetails } from "./details";
import { issueActions } from "./issue-actions";
import { relationsActions } from "./relations-actions";
import { IssuesMain } from "./issues-main";
import { createIssues, type SessionLike } from "./issues-state";
import { IssuesSidebar } from "./sidebar";

const VIEWS: readonly RailView[] = [{ id: "issues", label: "Issues", icon: "list-checks", actionId: "view.issues" }];

/** The whole window. `open` makes the window's session (`Library.open()` in the app). `check` is
 * `Setup.check()`. The rest is for the start code (`src/start/start-app.tsx`); a test app leaves it out:
 * `onSetupAgain` adds the "Set up again" action and buttons, and `takeOver` is asked once when the setup screen would show: if it
 * returns true, onboarding takes the window over and the setup check does not run. */
export function IssuesApp(props: {
  open: () => Promise<SessionLike>;
  check: () => Promise<Report>;
  onSetupAgain?: () => void;
  takeOver?: () => boolean;
}) {
  const setup = createSetupCheck(props.check, { auto: false });
  const issues = createIssues({ open: props.open });
  // The check starts when the setup screen shows (no saved issues, and a setup problem). With saved
  // issues the banner shows the same problem, and its button starts the check.
  const showsSetup = computed(() => issues.mode() === "setup");
  let askedTakeOver = false;
  effect(() => {
    if (!showsSetup()) return;
    untracked(() => {
      if (!askedTakeOver) {
        askedTakeOver = true;
        if (props.takeOver?.() === true) return;
      }
      setup.controls.start();
    });
  });
  const actions = [
    ...issueActions({
      ...issues.controls,
      hasIssue: issues.hasIssue,
      hasTarget: issues.hasTarget,
      canToggle: issues.canToggle,
      canSync: issues.canSync,
      canRefresh: issues.canRefresh,
      hasFilters: issues.hasFilters,
    }),
    ...relationsActions(issues.shown),
  ];
  return (
    <AppLayout
      views={VIEWS}
      currentView={() => "issues"}
      mainContext={() => "list"}
      detailsContext={() => (issues.shown.focused() ? "relations" : "details")}
      onContext={(context) => {
        issues.focus.context = context;
      }}
      actions={actions}
      layer={issues.filter.layer}
      setup={{ ...setup.controls, again: props.onSetupAgain }}
      sidebarOf={(shortcuts) => <IssuesSidebar issues={issues} shortcuts={shortcuts} />}
      main={(shortcuts, focusMain) => {
        issues.focus.main = focusMain;
        return <IssuesMain issues={issues} shortcuts={shortcuts} setup={setup} again={props.onSetupAgain !== undefined} />;
      }}
      detailsOf={(shortcuts) => <IssueDetails issues={issues} shortcuts={shortcuts} />}
    />
  );
}
