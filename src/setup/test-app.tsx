// A test-only app that shows the setup screen with scripted results, for the screenshot script
// (native/screenshots.native.tsx). App.tsx never imports it. It never calls `jira`: each press of
// "Check setup again" runs the next sample check. A macOS test window cannot replace a module, so
// the real App.tsx is not opened there.

import { mount } from "nsh";
import { Window } from "nsh/desktop";

import { AppLayout } from "../layout/app-layout";
import { MIN_WINDOW } from "../layout/sizes";
import "../ui/fonts";
import { badProjectReport, goodReport, manyProblemsReport, noConfigReport } from "./sample-reports";
import { SetupScreen } from "./setup-screen";
import { createSetupCheck } from "./setup-state";
import type { Report } from "jira";

let calls = 0;

/** The samples, in order: good, one bad project, many problems with long text, a check that could not
 * finish, no config, and a slow good one (so that the old result shows while it runs). */
function nextCheck(): Promise<Report> {
  const step = calls++ % 6;
  switch (step) {
    case 0:
      return Promise.resolve(goodReport());
    case 1:
      return Promise.resolve(badProjectReport());
    case 2:
      return Promise.resolve(manyProblemsReport());
    case 3:
      return Promise.reject(new Error("the setup check stopped before it finished"));
    case 4:
      return Promise.resolve(noConfigReport());
    default:
      return new Promise((resolve) => setTimeout(() => resolve(goodReport()), 2500));
  }
}

function Screen() {
  const check = createSetupCheck(nextCheck);
  return (
    <AppLayout
      views={[]}
      currentView={() => null}
      mainContext={() => "global"}
      setup={check.controls}
      main={(shortcuts) => <SetupScreen check={check} shortcuts={shortcuts} />}
    />
  );
}

mount(() => (
  <Window id="main" title="proji" titleBar={{ style: "hidden", height: 36 }} minSize={MIN_WINDOW}>
    {() => <Screen />}
  </Window>
));
