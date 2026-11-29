import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { Library, Onboarding, Setup } from "jira";
import { MIN_WINDOW } from "./src/layout/sizes";
import { StartApp } from "./src/start/start-app";
import "./src/ui/fonts"; // registers Inter

// First-run onboarding or the Issues view (`src/start/start-app.tsx` decides). Each window opens its own
// `Session` (the saved issues and their sync) and closes it with the window. `Onboarding.open()` returns
// at once in the real module, but a test stand-in gives a Promise, so it is called behind `async`.
// `<App />` is a component boundary: a component passed straight to `<Window>` is built again by signal
// reads (docs/nsh.md, story 1.1).
function App() {
  return (
    <StartApp
      status={() => Onboarding.status()}
      openOnboarding={async () => Onboarding.open()}
      copy={() => Onboarding.copy()}
      openLibrary={() => Library.open()}
      check={() => Setup.check()}
    />
  );
}

mount(() => (
  <Window id="main" title="proji" titleBar={{ style: "hidden", height: 36 }} minSize={MIN_WINDOW}>
    {() => <App />}
  </Window>
));
