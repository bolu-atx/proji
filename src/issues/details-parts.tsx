// The parts of the details pane: the header, the state line, the properties, the description and
// the comments. Each part is a row of the pane's `List`, so only the rows near the viewport exist.
// A `List` gives one row component other items as it scrolls, so every binding reads `props.item()`.
// Every sentence that depends on data is Rust's.

import { Text, View } from "nsh";
import type { BodyView, CommentView, Property, PullRequestView, RelRow, StatusKind } from "jira";

import type { Shortcuts } from "../shortcuts/bind";
import { Button } from "../ui/button";
import { Icon } from "../ui/icon";
import { IconButton } from "../ui/icon-button";
import { Mark } from "../ui/mark";
import { ProgressText } from "../ui/progress-text";
import { RichText } from "../ui/rich-text";
import { StatusIcon } from "../ui/status-icon";
import type { DetailsHost, DetailsRow, TimelineDates } from "./details-host";
import type { Details } from "./details-state";

/** One row of the pane's list. `kind` says which part draws it, `key` identifies it. */
export type Item =
  | { kind: "head"; key: "head"; head: HeadData }
  | { kind: "state"; key: "state" }
  | { kind: "changes"; key: "changes"; issueId: string }
  | { kind: "notes"; key: "notes"; lines: readonly string[] }
  | { kind: "dates"; key: "dates"; dates: TimelineDates }
  | { kind: "facts"; key: "facts"; row: DetailsRow }
  | { kind: "props"; key: "props"; props: readonly Property[] }
  | { kind: "rel"; key: string; row: RelRow }
  | { kind: "pulls"; key: "pulls"; title: string | null; note: string | null }
  | { kind: "pull"; key: string; pull: PullRequestView }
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

/** What the header shows: the list's row for the issue, or what Rust says about an issue that the list does not show. */
export interface HeadData {
  key: string;
  title: string;
  statusKind: StatusKind;
  statusName: string;
}

/** The key, the title and the status of the shown issue, and the buttons. It shows at once, from the row.
 * The buttons act on the shown issue, whatever has the keyboard focus. Back and forward are actions of the
 * list (`nav.back`, `nav.forward`): they are disabled when there is no step. */
export function Head(props: { head: () => HeadData; shortcuts: Shortcuts; issues: DetailsHost }) {
  const keys = (id: string) => props.shortcuts.keyOf(id);
  return (
    <View testID="details:summary" class="gap-3 px-4 pt-4">
      <View class="gap-1">
        <Text class="text-xs tabular-nums text-muted-foreground">{props.head().key}</Text>
        <Text testID="details:title" class="text-lg font-semibold leading-6 text-foreground">{props.head().title}</Text>
      </View>
      <View class="flex-row items-center gap-2">
        <StatusIcon kind={props.head().statusKind} />
        <Text class="text-[13px] text-foreground">{props.head().statusName}</Text>
      </View>
      <View class="flex-row flex-wrap gap-1">
        <IconButton testID="details:back" icon="arrow-left" label={props.shortcuts.labelOf("nav.back")} keys={keys("nav.back")} disabled={!props.issues.shown.canBack()} onPress={() => props.shortcuts.run("nav.back")} />
        <IconButton testID="details:forward" icon="arrow-right" label={props.shortcuts.labelOf("nav.forward")} keys={keys("nav.forward")} disabled={!props.issues.shown.canForward()} onPress={() => props.shortcuts.run("nav.forward")} />
        <IconButton testID="details:open" icon="external-link" label={props.shortcuts.labelOf("issue.openInJira")} keys={keys("issue.openInJira")} disabled={!props.issues.hasShownKey()} onPress={() => void props.issues.controls.openInJira("shown")} />
        <IconButton testID="details:copy" icon="copy" label={props.shortcuts.labelOf("issue.copyKey")} keys={keys("issue.copyKey")} disabled={!props.issues.hasShownKey()} onPress={() => void props.issues.controls.copyKey("shown")} />
        <IconButton testID="details:copy-link" icon="link-2" label={props.shortcuts.labelOf("issue.copyLink")} keys={keys("issue.copyLink")} disabled={!props.issues.hasShownKey()} onPress={() => void props.issues.controls.copyLink("shown")} />
      </View>
      <If when={props.issues.changes?.()}>
        {() => (
          <View testID="details:changes-buttons" class="gap-1">
            <View class="flex-row gap-1">
              <Button testID="details:status" icon="circle-dot" text="Status" label={props.shortcuts.labelOf("changes.status")} keys={keys("changes.status")} disabled={!props.issues.hasShownKey()} onPress={() => props.shortcuts.run("changes.status")} />
              <Button testID="details:assignee" icon="user" text="Assignee" label={props.shortcuts.labelOf("changes.assignee")} keys={keys("changes.assignee")} disabled={!props.issues.hasShownKey()} onPress={() => props.shortcuts.run("changes.assignee")} />
            </View>
            <View class="flex-row gap-1">
              <Button testID="details:labels" icon="tag" text="Labels" label={props.shortcuts.labelOf("changes.labels")} keys={keys("changes.labels")} disabled={!props.issues.hasShownKey()} onPress={() => props.shortcuts.run("changes.labels")} />
              <Button testID="details:comment" icon="message-square" text="Comment" label={props.shortcuts.labelOf("changes.comment")} keys={keys("changes.comment")} disabled={!props.issues.hasShownKey()} onPress={() => props.shortcuts.run("changes.comment")} />
            </View>
            <View class="flex-row gap-1">
              <Button testID="details:parent" icon="list-tree" text="Parent" label={props.shortcuts.labelOf("changes.parent")} keys={keys("changes.parent")} disabled={!props.issues.hasShownKey()} onPress={() => props.shortcuts.run("changes.parent")} />
            </View>
          </View>
        )}
      </If>
    </View>
  );
}

/** The timeline's words: the dates, then each problem with the dates and each date conflict, as text with an
 * icon, not color alone. Rust writes every sentence. They are for the issue that the pane SHOWS. */
export function Dates(props: { dates: () => TimelineDates }) {
  return (
    <View testID="details:dates" class="gap-1 px-4">
      <Fact label="Dates" value={props.dates().dates} testID="details:dates:text" />
      <Each of={[...props.dates().warnings, ...props.dates().conflicts]} key={(text) => text}>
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

/** Rust's sentences about the shown issue: it is not saved here, and the list does not show it. */
export function Notes(props: { lines: () => readonly string[] }) {
  return (
    <View testID="details:notes" class="gap-1 px-4">
      <Each of={props.lines()} key={(line) => line}>
        {(line) => <Text class="text-xs leading-4 text-muted-foreground">{line()}</Text>}
      </Each>
    </View>
  );
}

/** What the row says, until the details arrive. */
export function Facts(props: { row: () => DetailsRow }) {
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
            <View class="flex-1 flex-row items-start gap-2">
              <If when={item().mark}>{(mark) => <Mark testID={`details:mark:${item().id}`} mark={mark()} />}</If>
              <Text class={`flex-1 text-[13px] leading-5 ${item().known ? "text-foreground" : "text-muted-foreground"}`}>{item().value}</Text>
            </View>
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
      <View class="flex-row items-center gap-2">
        <Mark testID={`details:comment:${props.comment().id}:mark`} mark={props.comment().mark} />
        <Text class="text-[13px] font-medium text-foreground">{props.comment().author}</Text>
        <Text class="text-xs text-muted-foreground">{props.comment().dateText}</Text>
      </View>
      <Body body={() => props.comment().body} testID={`details:comment:${props.comment().id}:body`} />
    </View>
  );
}
