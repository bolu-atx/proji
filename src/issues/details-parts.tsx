// The parts of the details pane: the header, the state line, the properties, the description and
// the comments. Each part is a row of the pane's `List`, so only the rows near the viewport exist.
// A `List` gives one row component other items as it scrolls, so every binding reads `props.item()`.
// Every sentence that depends on data is Rust's.

import { Text, View } from "nsh";
import type { BodyView, CommentView, Property, ViewRow } from "jira";

import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { Icon } from "../ui/icon";
import { ProgressText } from "../ui/progress-text";
import { RichText } from "../ui/rich-text";
import { StatusIcon } from "../ui/status-icon";
import type { TimelineNotes } from "./details-host";
import type { Details } from "./details-state";

/** One row of the pane's list. `kind` says which part draws it, `key` identifies it. */
export type Item =
  | { kind: "head"; key: "head"; row: ViewRow }
  | { kind: "state"; key: "state" }
  | { kind: "dates"; key: "dates"; notes: TimelineNotes }
  | { kind: "facts"; key: "facts"; row: ViewRow }
  | { kind: "props"; key: "props"; props: readonly Property[] }
  | { kind: "description"; key: "description"; body: BodyView }
  | { kind: "comments"; key: "comments"; title: string }
  | { kind: "comment"; key: string; comment: CommentView };

export type ItemProps = { item: () => Item };

function Fact(props: { label: string; value: string; testID?: string }) {
  return (
    <If when={props.value !== ""}>
      <View testID={props.testID} class="min-h-7 flex-row items-start gap-3 py-1">
        <Text class="w-24 shrink-0 text-xs text-muted-foreground">{props.label}</Text>
        <Text class="flex-1 text-[13px] leading-5 text-foreground">{props.value}</Text>
      </View>
    </If>
  );
}

/** The key, the title and the status of the row, and the two buttons. It shows at once, from the row. */
export function Head(props: { row: () => ViewRow; shortcuts: Shortcuts }) {
  return (
    <View testID="details:summary" class="gap-3 px-4 pt-4">
      <View class="gap-1">
        <Text class="text-xs tabular-nums text-muted-foreground">{props.row().key}</Text>
        <Text testID="details:title" class="text-lg font-semibold leading-6 text-foreground">{props.row().title}</Text>
      </View>
      <View class="flex-row items-center gap-2">
        <StatusIcon kind={props.row().statusKind} />
        <Text class="text-[13px] text-foreground">{props.row().statusName}</Text>
      </View>
      <View class="flex-row flex-wrap gap-2">
        <Button testID="details:open" label={props.shortcuts.labelOf("issue.openInJira")} onPress={() => props.shortcuts.run("issue.openInJira")} />
        <Button testID="details:copy" label={props.shortcuts.labelOf("issue.copyKey")} onPress={() => props.shortcuts.run("issue.copyKey")} />
      </View>
    </View>
  );
}

/** The timeline's words: the dates, then each problem with the dates and each date conflict, as text with an
 * icon, not color alone. Rust writes every sentence. */
export function Dates(props: { notes: () => TimelineNotes }) {
  return (
    <View testID="details:dates" class="gap-1 px-4">
      <Fact label="Dates" value={props.notes().dates} testID="details:dates:text" />
      <Each of={[...props.notes().warnings, ...props.notes().conflicts]} key={(text) => text}>
        {(text) => (
          <View testID="details:dates:problem" role="group" accessibilityLabel={text()} class="flex-row items-start gap-2">
            <Icon name="triangle-alert" tone="warning" small />
            <Text class="flex-1 text-xs leading-4 text-muted-foreground">{text()}</Text>
          </View>
        )}
      </Each>
    </View>
  );
}

/** What the row says, until the details arrive. */
export function Facts(props: { row: () => ViewRow }) {
  return (
    <View testID="details:facts" class="gap-0.5 px-4">
      <Fact label="Parent" value={props.row().parentKey} />
      <Fact label="Created" value={props.row().dateText} />
      <Fact label="Updated" value={props.row().updatedText} />
      <Fact label="Due" value={props.row().dueText} />
      <Fact label="Labels" value={props.row().labelsText} />
    </View>
  );
}

/** Progress, then what Rust says about the last refresh, then when the details were fetched. A failure
 * is a line above the saved details: it never hides them. */
export function State(props: { details: Details }) {
  const details = () => props.details;
  const showsLoading = () => details().refreshing() || !details().loaded();
  return (
    <View testID="details:state" class="gap-1 px-4">
      <If when={showsLoading()}>
        <ProgressText testID="details:progress" text={details().view() === null ? "Loading the details…" : "Refreshing the details…"} />
      </If>
      <If when={details().notice()}>
        {(notice) => (
          <View testID="details:notice" role="group" accessibilityLabel={notice().text} class="flex-row items-start gap-2">
            <Icon name="triangle-alert" tone="warning" />
            <Text class="flex-1 text-xs leading-4 text-muted-foreground">{notice().text}</Text>
          </View>
        )}
      </If>
      <If when={details().readError()}>
        {(text) => (
          <View testID="details:read-error" class="flex-row items-start gap-2">
            <Icon name="triangle-alert" tone="warning" />
            <Text class="flex-1 text-xs leading-4 text-muted-foreground">{text()}</Text>
          </View>
        )}
      </If>
      <If when={details().view() === null && details().loaded() && !details().refreshing() ? details().missing() : null}>
        {(text) => <Text testID="details:missing" class="text-xs leading-4 text-muted-foreground">{text()}</Text>}
      </If>
      <If when={details().view()?.updatedText}>
        {(text) => <Text testID="details:updated" class="text-xs leading-4 text-muted-foreground">{text()}</Text>}
      </If>
    </View>
  );
}

/** The properties, as Rust wrote them. An unknown one says so. */
export function Props(props: { items: () => readonly Property[] }) {
  return (
    <View testID="details:props" class="gap-0.5 px-4">
      <Each of={props.items()} key={(item) => item.id}>
        {(item) => (
          <View testID={`details:prop:${item().id}`} class="min-h-7 flex-row items-start gap-3 py-1">
            <Text class="w-24 shrink-0 text-xs text-muted-foreground">{item().label}</Text>
            <Text class={`flex-1 text-[13px] leading-5 ${item().known ? "text-foreground" : "text-muted-foreground"}`}>{item().value}</Text>
          </View>
        )}
      </Each>
    </View>
  );
}

/** One text: Markdown with the one rich text component, or Rust's note when there is none to show. */
export function Body(props: { body: () => BodyView; testID: string }) {
  return (
    <View testID={props.testID} class="gap-1">
      <If when={props.body().markdown !== ""}>
        <RichText testID={`${props.testID}:text`} markdown={props.body().markdown} />
      </If>
      <If when={props.body().note}>{(note) => <Text testID={`${props.testID}:note`} class="text-xs leading-4 text-muted-foreground">{note()}</Text>}</If>
    </View>
  );
}

export function Description(props: { body: () => BodyView }) {
  return (
    <View class="gap-2 px-4 pt-2">
      <Text role="header" accessibilityLevel={2} class="text-[13px] font-medium text-foreground">Description</Text>
      <Body body={props.body} testID="details:description" />
    </View>
  );
}

export function CommentsTitle(props: { title: () => string }) {
  return (
    <View class="px-4 pt-2">
      <Text testID="details:comments-title" role="header" accessibilityLevel={2} class="text-[13px] font-medium text-foreground">{props.title()}</Text>
    </View>
  );
}

/** One comment: the author and the date, then the text. */
export function Comment(props: { comment: () => CommentView }) {
  return (
    <View testID={`details:comment:${props.comment().id}`} class="gap-1 border-t border-border px-4 py-2">
      <View class="flex-row items-baseline gap-2">
        <Text class="text-[13px] font-medium text-foreground">{props.comment().author}</Text>
        <Text class="text-xs text-muted-foreground">{props.comment().dateText}</Text>
      </View>
      <Body body={() => props.comment().body} testID={`details:comment:${props.comment().id}:body`} />
    </View>
  );
}
