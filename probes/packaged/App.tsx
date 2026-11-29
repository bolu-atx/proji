// The packaged-app probe. It is test code: it must never ship in the normal
// app. See probes/packaged/nsh.json for its own bundle ID.

import { effect, lifecycle, mount, Scroll, signal, Text, View } from "nsh";
import { TitleBar } from "nsh/base";
import { Window, windowState } from "nsh/desktop";
import { ShortcutsPanel } from "./shortcuts-panel";
import { bindShortcuts } from "./shortcuts";
import { StoragePanel } from "./storage-panel";

function Screen() {
  const dialogOpen = signal(false);
  const shortcuts = bindShortcuts(() => openDialog(), dialogOpen);

  function openDialog() {
    shortcuts.cancelSequence("dialog opened");
    dialogOpen.set(true);
  }

  // Leaving the app or the window ends a sequence.
  effect(() => {
    if (lifecycle() !== "active") shortcuts.cancelSequence("left the app");
  });
  effect(() => {
    if (windowState()?.focused === false) shortcuts.cancelSequence("window lost focus");
  });

  return (
    <View testID="root" class="flex-1 bg-background">
      <TitleBar testID="title-bar" class="items-center border-b border-border bg-background">
        <Text class="text-xs font-medium text-muted-foreground">proji probe: packaged app</Text>
      </TitleBar>
      <Scroll testID="body" class="flex-1">
        <View>
          <StoragePanel onFocus={() => shortcuts.cancelSequence("focus moved")} />
          <ShortcutsPanel
            shortcuts={shortcuts}
            dialogOpen={dialogOpen}
            setDialogOpen={(open) => dialogOpen.set(open)}
            openDialog={openDialog}
          />
        </View>
      </Scroll>
    </View>
  );
}

mount(() => (
  <Window id="main" title="proji probe" titleBar={{ style: "hidden", height: 36 }}>
    {Screen}
  </Window>
));
