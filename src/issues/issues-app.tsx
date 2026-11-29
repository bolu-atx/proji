// The Issues view in its window: one `Session` for the window, the layout, the actions, and the
// setup check. `App.tsx` and the test app both use it: they differ only in how the session opens.
//
// Startup (docs/architecture.md): the store opens and the saved issues show without waiting for
// the network or for the setup check. Then Rust decides whether a full sync is due
// (`startSyncIfNeeded`), and that sync checks the settings and the token itself. The setup check
// runs only when Rust says a setup problem is in the way (`attention.setup`: no or bad settings, no
// or bad token) and there are no saved issues to show, or when the person asks. So the settings are not checked twice at startup.

import { computed, effect, untracked } from "nsh";
import type { Report } from "jira";

import { AppLayout } from "../layout/app-layout";
import type { RailView } from "../layout/rail";
import { createSetupCheck } from "../setup/setup-state";
import { IssueDetails } from "./details";
import { issueActions } from "./issue-actions";
import { IssuesMain } from "./issues-main";
import { createIssues, type SessionLike } from "./issues-state";
import { IssuesSidebar } from "./sidebar";

const VIEWS: readonly RailView[] = [{ id: "issues", label: "Issues", icon: "list-checks", actionId: "view.issues" }];

/** The whole window. `open` makes the window's session (`Library.open()` in the app). `check` is
 * `Setup.check()`. */
export function IssuesApp(props: { open: () => Promise<SessionLike>; check: () => Promise<Report> }) {
  const setup = createSetupCheck(props.check, { auto: false });
  const issues = createIssues({ open: props.open });
  // The check starts when the setup screen shows (no saved issues, and a setup problem). With saved
  // issues the banner shows the same problem, and its button starts the check.
  const showsSetup = computed(() => issues.mode() === "setup");
  effect(() => {
    if (showsSetup()) untracked(() => setup.controls.start());
  });
  const actions = issueActions({
    ...issues.controls,
    hasIssue: issues.hasIssue,
    canToggle: issues.canToggle,
    canSync: issues.canSync,
  });
  return (
    <AppLayout
      views={VIEWS}
      currentView={() => "issues"}
      mainContext={() => "list"}
      actions={actions}
      setup={setup.controls}
      sidebarOf={(shortcuts) => <IssuesSidebar issues={issues} shortcuts={shortcuts} />}
      main={(shortcuts, focusMain) => {
        issues.focus.main = focusMain;
        return <IssuesMain issues={issues} shortcuts={shortcuts} setup={setup} />;
      }}
      detailsOf={(shortcuts) => <IssueDetails issues={issues} shortcuts={shortcuts} />}
    />
  );
}
