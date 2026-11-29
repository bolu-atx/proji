// The details pane: the selected row's summary at once, then the saved details, then the fresh ones.
// Rust makes the details and every sentence (`Session.readDetails`, `refreshDetails`). The pane is one
// `List`, so many comments build only the rows near the viewport (that keeps selection, which works
// inside one row's texts, quick with hundreds of comments). The List is focusable: with the focus in it,
// the arrow keys, Page Up and Down, Space, Home and End scroll it (nsh-platform-macos `input.rs`
// `key`), and j, k and the arrows do NOT change the selection: the list's actions only run while the
// list has the focus. A new selection starts at the top. A refresh of the same issue keeps the place.
//
// Where the relationships of story 4.2 go: a `relationships` section between the properties and the
// description, as another kind of row in `items` below, filled from Rust (`DetailsView`). Not built.

import { cleanup, computed, effect, List, Text, untracked, View } from "nsh";
import type { ListRef } from "nsh";

import type { Shortcuts } from "../shortcuts/bind";
import { Comment, CommentsTitle, Dates, Description, Facts, Head, type Item, Props, State } from "./details-parts";
import type { DetailsHost } from "./details-host";

/** The details pane. */
export function IssueDetails(props: { issues: DetailsHost; shortcuts: Shortcuts }) {
  let list: ListRef | undefined;
  const details = props.issues.details;
  const row = () => props.issues.selectedRow();
  cleanup(() => {
    props.issues.focus.details = () => {};
  });
  props.issues.focus.details = () => list?.focus();

  const items = computed<Item[]>(() => {
    const now = row();
    if (now === null || now.kind !== "issue") return [];
    const shown = details.view();
    const mine = shown !== null && shown.issueId === now.id ? shown : null;
    const out: Item[] = [
      { kind: "head", key: "head", row: now },
      { kind: "state", key: "state" },
    ];
    const notes = props.issues.notes?.() ?? null;
    if (notes !== null) out.push({ kind: "dates", key: "dates", notes });
    if (mine === null) {
      out.push({ kind: "facts", key: "facts", row: now });
      return out;
    }
    out.push({ kind: "props", key: "props", props: mine.properties });
    out.push({ kind: "description", key: "description", body: mine.description });
    out.push({ kind: "comments", key: "comments", title: mine.commentsTitle });
    for (const comment of mine.comments) out.push({ kind: "comment", key: `comment:${comment.id}`, comment });
    return out;
  });

  // A new selection starts at the top. The same issue refreshed keeps the place.
  effect(() => {
    details.id();
    untracked(() => list?.scrollToOffset({ offset: 0, animated: false }));
  });

  const of = <K extends Item["kind"]>(item: Item, kind: K) => (item.kind === kind ? (item as Extract<Item, { kind: K }>) : null);

  return (
    <View testID="details" class="flex-1">
      <If when={row() === null}>
        <View testID="details:empty" class="flex-1 items-center justify-center p-4">
          <Text class="text-[13px] leading-5 text-muted-foreground">Select an issue to see it here.</Text>
        </View>
      </If>
      <If when={row()?.kind === "group"}>
        <View testID="details:group" class="flex-1 items-center justify-center p-4">
          <Text class="text-center text-[13px] leading-5 text-muted-foreground">This is a group of issues. Select an issue to see it here.</Text>
        </View>
      </If>
      <If when={row()?.kind === "issue"}>
        <List
          ref={(node) => {
            list = node;
          }}
          testID="details:list"
          focusable
          accessibilityLabel="Issue details"
          class="flex-1 focus-visible:outline-2 focus-visible:outline-ring -outline-offset-2"
          contentClass="gap-3 pb-4"
          each={items()}
          keyExtractor={(item) => item.key}
          estimatedItemSize={96}
        >
          {(item) => (
            <View selectable class="gap-3">
              <If when={of(item(), "head")}>{(part) => <Head row={() => part().row} shortcuts={props.shortcuts} />}</If>
              <If when={of(item(), "state")}>{() => <State details={details} />}</If>
              <If when={of(item(), "dates")}>{(part) => <Dates notes={() => part().notes} />}</If>
              <If when={of(item(), "facts")}>{(part) => <Facts row={() => part().row} />}</If>
              <If when={of(item(), "props")}>{(part) => <Props items={() => part().props} />}</If>
              <If when={of(item(), "description")}>{(part) => <Description body={() => part().body} />}</If>
              <If when={of(item(), "comments")}>{(part) => <CommentsTitle title={() => part().title} />}</If>
              <If when={of(item(), "comment")}>{(part) => <Comment comment={() => part().comment} />}</If>
            </View>
          )}
        </List>
      </If>
    </View>
  );
}
