import { Text, View } from "nsh";
import type { CheckState } from "jira";

import { Icon, type IconName, type IconTone } from "../ui/icon";

/** The icon of a result. Each state has its own shape, so color is not the only sign. The word
 * next to it (`status`) is Rust's text. */
const STATE_ICON: Record<CheckState, { name: IconName; tone: IconTone }> = {
  passed: { name: "circle-check", tone: "success" },
  failed: { name: "circle-x", tone: "destructive" },
  notChecked: { name: "circle-minus", tone: "muted" },
};

/** One result (a project or the start date field): an icon, its title, which wraps, and its status
 * word. Both texts are Rust's. */
export function ResultRow(props: { testID: string; title: string; status: string; state: CheckState }) {
  return (
    <View testID={props.testID} role="group" class="flex-row items-start gap-2 py-1">
      <View class="pt-0.5">
        <Icon name={STATE_ICON[props.state].name} tone={STATE_ICON[props.state].tone} />
      </View>
      <Text class="flex-1 text-[13px] leading-5 text-foreground">{props.title}</Text>
      <Text class="text-xs leading-5 text-muted-foreground">{props.status}</Text>
    </View>
  );
}

/** A heading of the setup screen. */
export function SectionTitle(props: { text: string }) {
  return (
    <Text role="header" class="text-[13px] font-medium leading-5 text-foreground">
      {props.text}
    </Text>
  );
}
