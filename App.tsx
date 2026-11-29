import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { Setup } from "jira";
import { AppLayout } from "./src/layout/app-layout";
import { MIN_WINDOW } from "./src/layout/sizes";
import { createSetupCheck } from "./src/setup/setup-state";
import { SetupScreen } from "./src/setup/setup-screen";
import "./src/ui/fonts"; // registers Inter

function App() {
  // No view works yet, so the main area shows the Jira setup check. It starts now, in Rust, and the
  // first frame does not wait for it. Story 2.5 adds the first view.
  const check = createSetupCheck(() => Setup.check());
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

// `<App />` is a component boundary. A component passed straight to `<Window>` is built again by
// signal reads (docs/nsh.md, story 1.1).
mount(() => (
  <Window id="main" title="proji" titleBar={{ style: "hidden", height: 36 }} minSize={MIN_WINDOW}>
    {() => <App />}
  </Window>
));
