// The heading of one person, in a section of Planning (story 7.6) and in a lane of Sprint (story 7.7). It cannot be selected: a press
// does nothing. Rust writes the name and the count.

import { Text, View } from "nsh";
import type { PersonHeading as Heading } from "jira";

import { Icon } from "../ui/icon";

export function PersonHeading(props: { testID: string; person: Heading; height: number; /** In the tree of Planning: between its section and its issues. */ inTree?: boolean }) {
  return (
    <View
      testID={props.testID}
      role={props.inTree === true ? "treeitem" : "header"}
      accessibilityLabel={props.person.name}
      accessibilityLevel={props.inTree === true ? 2 : undefined}
      class="flex-row items-center gap-2"
      classList={{ "px-4": props.inTree === true, "px-1": props.inTree !== true }}
      style={{ height: props.height }}
    >
      <Icon name="user" tone="muted" small />
      <Text class="min-w-0 shrink truncate text-xs font-medium text-foreground">{props.person.title}</Text>
      <Text class="shrink-0 text-xs tabular-nums text-muted-foreground">{String(props.person.count)}</Text>
    </View>
  );
}
