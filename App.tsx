import { mount } from "nsh";
import { Library, Onboarding, Setup } from "jira";
import { AppWindow } from "./src/start/app-window";
import "./src/ui/fonts"; // registers Inter

// First-run onboarding or the Issues view (`src/start/start-app.tsx` decides), in the app's one window
// (`src/start/app-window.tsx`). Each opening of the window has its own `Session` (the saved issues and their
// sync) and closes it with the window. `Onboarding.open()` returns at once in the real module, but a test
// stand-in gives a Promise, so it is called behind `async`.
mount(() => (
  <AppWindow
    status={() => Onboarding.status()}
    openOnboarding={async () => Onboarding.open()}
    copy={() => Onboarding.copy()}
    openLibrary={() => Library.open()}
    check={() => Setup.check()}
  />
));
