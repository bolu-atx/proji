// The content of one row, drawn the same way by all three views, so that the comparison is fair.
// A row keeps no state: it reads the selected ID and the open rows by the row's issue ID. A `List`
// gives one row component other items as it scrolls, so `props.item()` is read in each binding.

import { Image, Text, View, token } from "nsh";

import chevron from "./icons/chevron.svg";
import todo from "./icons/status-todo.svg";
import progress from "./icons/status-progress.svg";
import done from "./icons/status-done.svg";
import { close, isOpen, open, select } from "./actions";
import { HEADER_H, INDENT, MAX_INDENT_LEVELS, ROW_H } from "./metrics";
import type { Header, Item, Node } from "./model";
import { selectedId, type Layout } from "./state";

const STATUS_ICON = { todo, progress, done } as const;
const STATUS_TOKEN = { todo: "status-todo", progress: "status-progress", done: "status-done" } as const;

type Category = keyof typeof STATUS_ICON;

function category(node: Node): Category {
  return node.issue.statusCategory as Category;
}

/** The arrow of a parent or group. A press opens or closes it and leaves the selection. */
function Arrow(props: { id: () => string; shown: () => boolean; width?: () => number; onPress?: () => void }) {
  return (
    <View
      class="h-5 items-center justify-center"
      style={{ width: props.width?.() ?? 20 }}
      testID={`arrow-${props.id()}`}
      role={props.shown() ? "button" : undefined}
      accessibilityLabel={props.shown() ? (isOpen(props.id()) ? "Close" : "Open") : undefined}
      onPress={() => {
        const id = props.id();
        if (!props.shown()) return;
        if (isOpen(id)) close(id);
        else open(id);
        props.onPress?.();
      }}
    >
      <If when={props.shown()}>
        <Image
          src={chevron}
          style={{ width: 14, height: 14, tintColor: token("muted-foreground"), transform: [{ rotate: isOpen(props.id()) ? "90deg" : "0deg" }] }}
        />
      </If>
    </View>
  );
}

function IssueRow(props: { item: () => Item; layout: () => Layout; semantics: boolean; onPress?: () => void }) {
  const node = () => props.item() as Node;
  const selected = () => selectedId() === node().id;
  const tree = () => props.layout() === "tree";
  const parent = () => node().children.length > 0;
  return (
    <View
      class="flex-row items-center px-4 gap-2"
      classList={{ "bg-accent": selected(), "hover:bg-accent/50": !selected() }}
      style={{ height: ROW_H }}
      testID={`row-${node().id}`}
      role={props.semantics ? "treeitem" : undefined}
      accessibilityLabel={props.semantics ? `${node().issue.key} ${node().issue.title}` : undefined}
      accessibilityLevel={props.semantics ? (tree() ? node().depth + 1 : 1) : undefined}
      accessibilityState={
        props.semantics ? { selected: selected(), expanded: tree() && parent() ? isOpen(node().id) : undefined } : undefined
      }
      onPress={() => {
        select(node().id);
        props.onPress?.();
      }}
    >
      <View style={{ width: tree() ? Math.min(node().depth, MAX_INDENT_LEVELS) * INDENT : 0 }} />
      <Arrow id={() => node().id} shown={() => tree() && parent()} width={() => (tree() ? 20 : 0)} onPress={props.onPress} />
      <Image src={STATUS_ICON[category(node())]} style={{ width: 14, height: 14, tintColor: token(STATUS_TOKEN[category(node())]) }} />
      <Text class="w-20 text-xs text-muted-foreground tabular-nums" style={{ flexShrink: 0 }}>
        {node().issue.key}
      </Text>
      <Text class="flex-1 truncate text-sm text-foreground">{node().issue.title}</Text>
      <If when={tree() && parent()}>
        <Text class="text-xs text-muted-foreground tabular-nums">{`${node().doneChildren}/${node().children.length}`}</Text>
      </If>
      <If when={!tree() && node().parent}>
        <Text class="text-xs text-muted-foreground tabular-nums">{node().parent?.issue.key ?? ""}</Text>
      </If>
    </View>
  );
}

function HeaderRow(props: { item: () => Item; semantics: boolean; onPress?: () => void }) {
  const header = () => props.item() as Header;
  const selected = () => selectedId() === header().id;
  return (
    <View
      class="flex-row items-center px-4 gap-2 border-b border-border bg-muted"
      classList={{ "bg-accent": selected() }}
      style={{ height: HEADER_H }}
      testID={`row-${header().id}`}
      role={props.semantics ? "treeitem" : undefined}
      accessibilityLabel={props.semantics ? `${header().status}, ${header().count} issues` : undefined}
      accessibilityLevel={props.semantics ? 1 : undefined}
      accessibilityState={props.semantics ? { selected: selected(), expanded: isOpen(header().id) } : undefined}
      onPress={() => {
        select(header().id);
        props.onPress?.();
      }}
    >
      <Arrow id={() => header().id} shown={() => true} onPress={props.onPress} />
      <Text class="text-sm font-medium text-foreground">{header().status}</Text>
      <Text class="text-xs text-muted-foreground tabular-nums">{header().count}</Text>
    </View>
  );
}

/** One row of either layout. `semantics` says that the row tells screen readers its own role,
 * level and state: a `List` row does, and a `Tree` row does not, because the Tree does it. */
export function RowContent(props: { item: () => Item; layout: () => Layout; semantics: boolean; onPress?: () => void }) {
  return (
    <If
      when={props.item().kind === "header"}
      else={<IssueRow item={props.item} layout={props.layout} semantics={props.semantics} onPress={props.onPress} />}
    >
      <HeaderRow item={props.item} semantics={props.semantics} onPress={props.onPress} />
    </If>
  );
}
