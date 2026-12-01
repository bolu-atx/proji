// The app's one window. NSH 0.7.2 does not run the cleanups of a window's content when the person closes the window
// (proven with a small app), and macOS keeps the app running. Without this, the session and its sync would go on, the
// comment draft would not be saved, and a press on the Dock icon would do nothing. So the window is controlled:
// - Its content is in an `If`. Closing the window removes it, so every cleanup runs and the session closes.
// - Each opening has its own number. NSH keeps the old content's `If`, and it must never show again when the window
//   opens again: it would open a second session.
// - The Dock icon (`reopen`) opens the window again, or brings it to the front.
// - It does not close by itself (`closeOnPress={false}`): the close button, the Close item and Cmd+W only ask (`close-guard.ts`), because
//   closing can lose changes that still wait (story 8.10). `closeWindow` is the one way to close it.
// - `inOrder` is made here, outside the window: the next opening's session waits for the old one to close.

import { cleanup, signal, untracked } from "nsh";
import { Application, Window } from "nsh/desktop";
import type { JSX } from "nsh/types";

import { MIN_WINDOW } from "../layout/sizes";
import { createCloseGuard } from "./close-guard";
import { inOrder } from "./library-gate";
import { StartApp } from "./start-app";

/** The window, with `StartApp` in it. The props are `StartApp`'s: the Rust calls, or a test's stand-ins. */
export function AppWindow(props: Parameters<typeof StartApp>[0]): JSX.Element {
  const openLibrary = inOrder(() => props.openLibrary());
  let count = 1;
  /** The number of the opening that shows, or `null` while the window is closed. */
  const opening = signal<number | null>(count);
  cleanup(
    Application.on("reopen", () => {
      if (untracked(opening) === null) opening.set(++count);
      else untracked(() => Window.get("main"))?.focus();
    }),
  );
  const closeWindow = () => opening.set(null);
  const guard = createCloseGuard(closeWindow);
  function content() {
    const mine = untracked(opening);
    return (
      <If when={mine !== null && opening() === mine}>
        <StartApp status={props.status} openOnboarding={props.openOnboarding} copy={props.copy} openLibrary={openLibrary} check={props.check} guardClose={guard.guardClose} />
      </If>
    );
  }
  return (
    <Window
      id="main"
      title="proji"
      titleBar={{ style: "hidden", height: 36 }}
      minSize={MIN_WINDOW}
      open={opening() !== null}
      closeOnPress={false}
      onClosePress={guard.asked}
      onOpenChange={(event) => {
        if (!event.open) closeWindow();
      }}
    >
      {content}
    </Window>
  );
}
