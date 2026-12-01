// The dialog that every change screen uses: a layer over the window with a title for screen readers, a header, and Esc and a press on the
// backdrop as one "cancel". The caller owns `open`. NSH puts the keyboard focus back where it was when the dialog goes. Written, not run.

import { Text, View } from "nsh";
import { Dialog } from "nsh/base";
import type { JSX } from "nsh/types";

/** A dialog with a header (the title and the key of the issue). `role="alertdialog"` is for a question that needs a yes or no. */
export function ChangeDialog(props: {
  testID: string;
  name: string;
  title: string;
  open: boolean;
  onCancel: () => void;
  width?: number;
  question?: boolean;
  /** On a real Jira site (story 8.6): Rust's sentence about which site and project a change goes to. */
  note?: string | null;
  children: JSX.Element;
}) {
  return (
    <Dialog
      testID={props.testID}
      backdropTestID={`${props.testID}-backdrop`}
      open={props.open}
      animation="none"
      role={props.question === true ? "alertdialog" : "dialog"}
      accessibilityLabel={props.name}
      onCancel={props.onCancel}
      // Escape and a press on the backdrop are only an attempt: the caller decides (a menu with steps goes back, then closes). If the dialog
      // closed itself, it would stay closed while the caller still holds `open`, and `onOpenChange` would call `onCancel` a second time.
      closeOnEscape={false}
      closeOnBackdropPress={false}
      onOpenChange={(event) => {
        if (!event.open) props.onCancel();
      }}
      class="m-auto overflow-hidden rounded-(--radius) border border-border bg-popover shadow-2xl"
      style={{ width: props.width ?? 440 }}
      backdropClass="bg-background/60"
    >
      <View class="gap-0">
        <View class="gap-0.5 border-b border-border px-3 py-2">
          <Text role="header" class="text-[13px] font-medium text-popover-foreground">{props.title}</Text>
          <If when={props.note}>{(note) => <Text testID={`${props.testID}-real`} class="text-xs leading-4 text-warning">{note()}</Text>}</If>
        </View>
        {props.children}
      </View>
    </Dialog>
  );
}
