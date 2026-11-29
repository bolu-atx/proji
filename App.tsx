import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { AppLayout } from "./src/layout/app-layout";
import { MIN_WINDOW } from "./src/layout/sizes";
import { EmptyState } from "./src/ui/empty-state";
import "./src/ui/fonts"; // registers Inter

function App() {
  // No view works yet, so the rail is empty and the main area is empty. Story 2.5 adds the first.
  return (
    <AppLayout views={[]} currentView={() => null} mainContext={() => "global"}>
      <EmptyState message="Nothing to show yet." />
    </AppLayout>
  );
}

// `<App />` is a component boundary. A component passed straight to `<Window>` is built again by
// signal reads (docs/nsh.md, story 1.1).
mount(() => (
  <Window id="main" title="proji" titleBar={{ style: "hidden", height: 36 }} minSize={MIN_WINDOW}>
    {() => <App />}
  </Window>
));
