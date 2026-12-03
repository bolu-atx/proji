import { Overlay, Text, View } from "nsh";
import { Toast, ToastStack } from "nsh/base";

import { IconButton } from "../ui/icon-button";
import { Icon } from "../ui/icon";
import type { Toasts } from "./toast-state";

/** The window's toasts, at the bottom right over every view. A toast takes no keys: Escape stays with the menus and the
 * views, so a toast is swiped away, closes by itself, or (when it stays) has a close button. The pointer on the stack
 * stops the timers. The screen reader reads each toast once as it shows. */
export function ToastLayer(props: { toasts: Toasts }) {
  return (
    <Overlay style={{ position: "absolute", right: 16, bottom: 16, width: 360 }}>
      <ToastStack
        testID="toasts"
        placement="bottomRight"
        closeOnEscape={false}
        class="w-full"
        onExpandedChange={({ expanded }) => props.toasts.setExpanded(expanded)}
      >
        <Each of={props.toasts.shown()} key={(toast) => toast.id}>
          {(toast) => (
            <Toast
              testID={`toast:${toast().id}`}
              transitionStatus={toast().status}
              accessibilityLabel={toast().title === null ? toast().text : `${toast().title}. ${toast().text}`}
              onDismissRequest={() => props.toasts.dismiss(toast().id)}
              class="w-full flex-row items-start gap-2 rounded-md border border-border bg-popover px-3 py-2 shadow-lg transition-opacity duration-150"
              startingClass="opacity-0"
              endingClass="opacity-0"
            >
              <Icon name={toast().sticky ? "triangle-alert" : "circle-check"} tone={toast().sticky ? "warning" : "success"} />
              <View class="min-w-0 flex-1 gap-0.5">
                <If when={toast().title}>{(title) => <Text class="text-[13px] font-medium text-foreground">{title()}</Text>}</If>
                <Text class="text-xs leading-4 text-muted-foreground">{toast().text}</Text>
              </View>
              <If when={toast().sticky}>
                <IconButton testID={`toast-close:${toast().id}`} icon="x" label="Dismiss" onPress={() => props.toasts.dismiss(toast().id)} />
              </If>
            </Toast>
          )}
        </Each>
      </ToastStack>
    </Overlay>
  );
}
