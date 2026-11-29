import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { Library, Setup } from "jira";
import { MIN_WINDOW } from "./src/layout/sizes";
import { IssuesApp } from "./src/issues/issues-app";
import "./src/ui/fonts"; // registers Inter

// The Issues view. Each window opens its own `Session` (the saved issues and their sync) and
// closes it with the window. `<App />` is a component boundary: a component passed straight to
// `<Window>` is built again by signal reads (docs/nsh.md, story 1.1).
function App() {
  return <IssuesApp open={() => Library.open()} check={() => Setup.check()} />;
}

mount(() => (
  <Window id="main" title="proji" titleBar={{ style: "hidden", height: 36 }} minSize={MIN_WINDOW}>
    {() => <App />}
  </Window>
));
