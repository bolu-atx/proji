// A test-only twin of App.tsx: the SAME `AppWindow`, with `Onboarding.status`, `Onboarding.open`,
// `Library.open` and `Setup.check` answered inside the app by `start-bridge-app.ts`, from the plain data in
// `host.params.start` and the test's commands. App.tsx never imports this
// file or the bridge. Nothing here calls Rust but `Onboarding.copy()`, which only builds fixed texts
// (`ext/jira/src/onboarding/text.rs`): no file, token, network, browser or clipboard. The links, "Open in Jira"
// and "Copy issue key" go through `openUrl`, `Views.issueUrl` and `Clipboard.writeText`, which the test's
// `open` replaces. `openStart` (`start-bridge-client.ts`) is the ONLY opener, and `scripts/check-app-opens.py`
// refuses any other. Opened in any other way, there is no `host.params.start`: the window stays empty and no
// app code, bridge, browser or clipboard call runs.

import { host, mount } from "nsh";
import { Window } from "nsh/desktop";
import { Onboarding } from "jira";

import "../ui/fonts";
import { AppWindow } from "./app-window";
import { installStartBridge } from "./start-bridge-app";
import type { StartData } from "./start-bridge-protocol";

const start = host.params["start"] as StartData | undefined;
const bridge = start === undefined ? null : installStartBridge(start);

mount(() =>
  bridge === null ? (
    <Window id="main" title="proji" />
  ) : (
    <AppWindow
      status={bridge.props.status}
      openOnboarding={bridge.props.openOnboarding}
      copy={() => Onboarding.copy()}
      openLibrary={bridge.props.openLibrary}
      check={bridge.props.check}
    />
  ),
);
