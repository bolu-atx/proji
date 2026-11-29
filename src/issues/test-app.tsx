// A test-only app for the screenshot script (native/screenshots.native.tsx). App.tsx never imports it.
// It is the real Issues view (`IssuesApp`) with a stand-in session and made-up data: a macOS test
// window cannot replace a module, so the real App.tsx is not opened there. `open`'s
// `host.params.scenario` picks the state (see `scenarios.ts`). It never calls `jira`'s Rust.

import { host, mount } from "nsh";
import { Window } from "nsh/desktop";

import { MIN_WINDOW } from "../layout/sizes";
import "../ui/fonts";
import { IssuesApp } from "./issues-app";
import { scenarioCheck, scenarioOpen } from "./scenarios";

const scenario = String(host.params["scenario"] ?? "list");

function App() {
  return <IssuesApp open={scenarioOpen(scenario)} check={scenarioCheck(scenario)} />;
}

mount(() => (
  <Window id="main" title="proji" titleBar={{ style: "hidden", height: 36 }} minSize={MIN_WINDOW}>
    {() => <App />}
  </Window>
));
