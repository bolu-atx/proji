// Probe controls. Selection and scrolling stay instant; the palette opens without motion.
import { signal, Text } from "nsh";
import { Button, Command, Dialog, Input } from "nsh/base";
import { backgroundError, lastSaveError, saveFailures, backgroundOn, backgroundStatus, shownRevision, toggleBackground } from "./background";
import { ACTIONS, hint, paletteOpen } from "./keybindings";
import { treeImpl } from "./state";

export function BackgroundControls() {
  const text = signal("");
  return <>
    <Button testID="background-toggle" accessibilityLabel="Background updates" disabled={treeImpl() !== "flat-list"}
      class="h-6 rounded-md border border-input px-2 hover:bg-accent/50 focus-visible:outline-2 focus-visible:outline-ring"
      onPress={toggleBackground}>
      <Text class="text-xs text-foreground">{`Updates ${backgroundOn() ? "on" : "off"} ${hint("background.toggle")}`}</Text>
    </Button>
    <Input testID="typing" accessibilityLabel="Typing during updates" placeholder="Type here"
      class="h-6 w-24 rounded-md border border-input px-2 text-xs text-foreground focus-visible:outline-2 focus-visible:outline-ring"
      value={text()} onChange={({ value }) => text.set(value)} />
    <If when={backgroundStatus() !== "off" || backgroundError() || saveFailures() > 0}>
      <Text testID="background-status" class="text-xs text-muted-foreground">{[saveFailures() > 0 ? `${saveFailures()} failed save${saveFailures() > 1 ? "s" : ""}: ${lastSaveError()}` : "", backgroundError(), `${backgroundStatus()} r${shownRevision()}`].filter(Boolean).join("   ")}</Text>
    </If>
  </>;
}

export function ProbePalette() {
  return <Dialog open={paletteOpen()} animation="none" accessibilityLabel="Probe commands" onOpenChange={({ open }) => paletteOpen.set(open)}
    class="m-auto w-96 rounded-md border border-border bg-popover p-4">
    <Command accessibilityLabel="Probe commands" autoFocus placeholder="Find a command"
      items={ACTIONS.filter((a) => a.id !== "palette.open").map((a) => ({ id: a.id, label: a.label, shortcut: a.keys[0], disabled: a.id === "background.toggle" && treeImpl() !== "flat-list" }))}
      class="gap-2" searchClass="h-7 border border-input px-2 text-sm text-foreground" listClass="max-h-96"
      itemClass="h-7 px-2 text-sm text-foreground focus:bg-accent" empty={<Text class="text-muted-foreground">No matching command.</Text>}
      onCancel={() => paletteOpen.set(false)} onSelect={({ id }) => {
        paletteOpen.set(false);
        ACTIONS.find((a) => a.id === id)?.run();
      }} />
  </Dialog>;
}
