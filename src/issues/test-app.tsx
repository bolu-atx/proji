// A test-only app for the screenshot script (native/screenshots.test.tsx) and for tests that drive a
// stand-in from the app's side (`bridge-app.ts`, `bridge-client.ts`). App.tsx never imports it.
// It is the real Issues view (`IssuesApp`) with a stand-in session and made-up data: a macOS test
// window cannot replace a module, so the real App.tsx is not opened there. `open`'s
// `host.params.scenario` picks the state (see `scenarios.ts`); with `bridge: true` a test sends the
// session plain data and commands instead. It never calls `Library.open`, `Setup.check` or a sync.

import { host, mount } from "nsh";
import { Window } from "nsh/desktop";

import { MIN_WINDOW } from "../layout/sizes";
import "../ui/fonts";
import { installBridge } from "./bridge-app";
import type { BridgeData } from "./bridge-protocol";
import { IssuesApp } from "./issues-app";
import { scenarioCheck, scenarioOpen } from "./scenarios";

const scenario = String(host.params["scenario"] ?? "list");
/** The app-side stand-in, with a test's plain data: `null` in the real app and for a screenshot. */
const bridge = host.params["bridge"] === true ? installBridge((host.params["stand"] ?? {}) as BridgeData) : null;

function App() {
  return <IssuesApp open={bridge === null ? scenarioOpen(scenario) : () => Promise.resolve(bridge.session)} check={scenarioCheck(scenario)} />;
}

mount(() => (
  <Window id="main" title="proji" titleBar={{ style: "hidden", height: 36 }} minSize={MIN_WINDOW}>
    {() => <App />}
  </Window>
));
