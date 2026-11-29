import { signal, Text, View } from "nsh";
import { Dialog, Input } from "nsh/base";
import { Line, ProbeButton, Section } from "./controls";
import type { Shortcuts } from "./shortcuts";

/** The shortcut checks: state a person can read, two buttons to move focus,
 * a text input and a dialog. `shortcuts` and the dialog state belong to the
 * screen, which also ends sequences when the window loses focus. */
export function ShortcutsPanel(props: {
  shortcuts: Shortcuts;
  dialogOpen: () => boolean;
  setDialogOpen: (open: boolean) => void;
  openDialog: () => void;
}) {
  const typed = signal("");
  const cancelForFocus = () => props.shortcuts.cancelSequence("focus moved");

  return (
    <Section title="Shortcuts">
      <View class="gap-2">
        <Line label="Last action" testID="last-action" value={() => props.shortcuts.lastAction()} />
        <Line label="Sequence" testID="sequence-state" value={() => (props.shortcuts.sequenceOpen() ? "open" : "closed")} />
        <Text class="text-xs text-muted-foreground">
          g i, j, ?, d (dialog), Cmd+K, Esc. A wrong key ends a sequence and does nothing else.
        </Text>
        <Input
          testID="typing-input"
          value={typed()}
          onChange={(e) => typed.set(e.value)}
          onFocus={cancelForFocus}
          placeholder="Type here: g, j and d must type"
          class="rounded-md border border-input bg-background px-2 py-1 text-xs text-foreground focus-visible:outline-2 focus-visible:outline-ring"
        />
        <View class="flex-row gap-2">
          <ProbeButton testID="focus-a" label="Focus A" onFocus={cancelForFocus} onPress={() => {}} />
          <ProbeButton testID="focus-b" label="Focus B" onFocus={cancelForFocus} onPress={() => {}} />
          <ProbeButton testID="open-dialog" label="Open dialog" onFocus={cancelForFocus} onPress={props.openDialog} />
        </View>
      </View>
      <Dialog
        testID="probe-dialog"
        open={props.dialogOpen()}
        onOpenChange={(e) => props.setDialogOpen(e.open)}
        animation="none"
        accessibilityLabel="Probe dialog"
        class="m-auto gap-3 rounded-(--radius) border border-border bg-popover p-4"
        backdropClass="bg-background/80"
        backdropTestID="dialog-backdrop"
      >
        <Text class="text-sm text-popover-foreground">Probe dialog. Press Esc to close it.</Text>
        <ProbeButton testID="close-dialog" label="Close" onPress={() => props.setDialogOpen(false)} />
      </Dialog>
    </Section>
  );
}
