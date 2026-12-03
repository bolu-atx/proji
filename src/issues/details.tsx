// The details pane: the shown issue's summary at once, then the saved details, then the fresh ones.
// Rust makes the details, the relationships and every sentence (`Session.readDetails`, `refreshDetails`,
// `readRelations`). The pane is one `List`, so many comments build only the rows near the viewport (that keeps
// selection, which works inside one row's texts, quick with hundreds of comments). The List is focusable: with the focus in it,
// the arrow keys, Page Up and Down, Space, Home and End scroll it (nsh-platform-macos `input.rs`
// `key`), and j, k and the arrows do NOT change the list's selection: the list's actions only run while the
// list has the focus. A new issue starts at the top. A refresh of the same issue keeps the place.
//
// The relationships (story 4.2) are rows of the same List, between the properties and the description. While
// they have the keyboard focus (`shown.focused()`, set by `r`, and ended by Esc or by the focus leaving the pane)
// the action context is `relations`: j, k, the arrows and Enter then move the cursor between entries and open one.
// The pane shows the SHOWN issue (`relations-state.ts`): usually the selected row, but also an issue that the list does
// not show, and then it says so (Rust's sentence).

import { cleanup, computed, effect, List, Text, untracked, View } from "nsh";
import type { ListRef } from "nsh";
import type { RelRow } from "jira";

import type { Changes } from "../changes/changes-state";

import type { Shortcuts } from "../shortcuts/bind";
import { Comment, CommentsTitle, Dates, Description, Facts, Head, type HeadData, type Item, Notes, Props, State } from "./details-parts";
import type { DetailsHost } from "./details-host";
import { IssueChanges, hasChanges } from "../changes/issue-changes";
import { PullRow, PullsTitle } from "./details-pulls";
import { RelationsRow } from "./relations-parts";
import { afterFrame } from "./scroll-track";

/** The details pane. */
export function IssueDetails(props: {
  issues: DetailsHost;
  shortcuts: Shortcuts;
  /** Shows the details pane if the person hid it: opening an issue's details shows it again. True if
   * it was hidden. */
  showPane?: () => boolean;
}) {
  let list: ListRef | undefined;
  const details = props.issues.details;
  const shown = props.issues.shown;
  const shownId = () => shown.id();
  const row = () => {
    const id = shownId();
    return id === null ? null : props.issues.rowOf(id);
  };
  const group = () => {
    const now = props.issues.selectedRow();
    return shownId() === null && now !== null && now.kind === "group";
  };
  cleanup(() => {
    props.issues.focus.details = () => {};
  });
  props.issues.focus.details = () => {
    // A pane that was hidden is laid out in the next frame: the list can take the focus then.
    if (props.showPane?.() === true) void afterFrame().then(() => list?.focus());
    else list?.focus();
  };

  /** The header: the list's row if it shows the issue, else what Rust says about it (or what the entry that opened it said). */
  const head = computed<HeadData>(() => {
    const now = row();
    if (now !== null) return { key: now.key, title: now.title, statusKind: now.statusKind, statusName: now.statusName };
    const known = shown.relations()?.subject ?? shown.provisional();
    if (known !== null) return { key: known.key, title: known.title, statusKind: known.statusKind, statusName: known.statusName };
    return { key: "", title: "Loading…", statusKind: "unknown", statusName: "" };
  });
  /** Rust's sentences about the issue: not saved here, and not in the list you are looking at. */
  const notes = computed<string[]>(() => {
    const id = shownId();
    const found = shown.relations();
    const out: string[] = [];
    if (found === null || id === null) return out;
    if (found.subject.notSavedText !== undefined && found.subject.notSavedText !== null) out.push(found.subject.notSavedText);
    if (found.subject.linkDataText !== undefined && found.subject.linkDataText !== null) out.push(found.subject.linkDataText);
    if (!props.issues.inRows(id)) out.push(found.outsideText);
    const note = row()?.note;
    if (note !== undefined && note !== null) out.push(note);
    return out;
  });

  /** The timeline's dates, only for the issue that the pane SHOWS: never one issue's dates under another issue. */
  const dates = () => props.issues.dates?.() ?? null;

  const items = computed<Item[]>(() => {
    const id = shownId();
    if (id === null) return [];
    const now = row();
    const shownDetails = details.view();
    const mine = shownDetails !== null && shownDetails.issueId === id ? shownDetails : null;
    const out: Item[] = [
      { kind: "head", key: "head", head: head() },
      { kind: "state", key: "state" },
    ];
    const changes = props.issues.changes?.() ?? null;
    if (changes !== null && hasChanges(changes, id)) out.push({ kind: "changes", key: "changes", issueId: id });
    if (notes().length > 0) out.push({ kind: "notes", key: "notes", lines: notes() });
    if (dates() !== null) out.push({ kind: "dates", key: "dates", dates: dates()! });
    if (mine === null) {
      if (now !== null) out.push({ kind: "facts", key: "facts", row: now });
    } else {
      out.push({ kind: "props", key: "props", props: mine.properties });
    }
    for (const rel of shown.relations()?.rows ?? []) out.push({ kind: "rel", key: rel.id, row: rel });
    if (mine !== null && (mine.pullRequestsTitle != null || mine.pullRequestsNote != null)) {
      out.push({ kind: "pulls", key: "pulls", title: mine.pullRequestsTitle ?? null, note: mine.pullRequestsNote ?? null });
      for (const pull of mine.pullRequests) out.push({ kind: "pull", key: `pull:${pull.url}`, pull });
    }
    if (mine !== null) {
      out.push({ kind: "description", key: "description", body: mine.description });
      out.push({ kind: "comments", key: "comments", title: mine.commentsTitle });
      for (const comment of mine.comments) out.push({ kind: "comment", key: `comment:${comment.id}`, comment });
    }
    return out;
  });

  // A new issue starts at the top. The same issue refreshed keeps the place. A back or forward step waits for its rows.
  effect(() => {
    details.id();
    untracked(() => {
      if (shown.restoring() === null) list?.scrollToOffset({ offset: 0, animated: false });
    });
  });
  // The place of a back or forward step: once the relationships and the saved details of that issue are here.
  effect(() => {
    const place = shown.restoring();
    if (place === null || shown.relations() === null || !details.loaded()) return;
    const all = items();
    untracked(() => {
      shown.restored();
      const at = place.rowKey === null ? -1 : all.findIndex((item) => item.key === place.rowKey);
      if (at < 0) list?.scrollToOffset({ offset: 0, animated: false });
      else list?.scrollToIndex({ index: at, animated: false, viewOffset: -place.offset });
    });
  });
  // The pane's own place, for the history, and a way to bring an entry into view.
  shown.hooks.place = async () => {
    const at = (await list?.measureScrollPosition()) ?? null;
    const item = at === null ? undefined : untracked(items)[at.index];
    return { rowKey: item?.key ?? null, offset: at?.offset ?? 0 };
  };
  shown.hooks.reveal = (entryId) => {
    const at = untracked(items).findIndex((item) => item.key === entryId);
    if (at >= 0) list?.scrollToIndex({ index: at, animated: false, viewPosition: 0.5 });
  };

  const of = <K extends Item["kind"]>(item: Item, kind: K) => (item.kind === kind ? (item as Extract<Item, { kind: K }>) : null);
  const relRow = (item: Item): RelRow | null => (item.kind === "rel" ? item.row : null);

  return (
    <View testID="details" class="flex-1" onFocusOut={shown.leave}>
      <If when={shownId() === null && !group()}>
        <View testID="details:empty" class="flex-1 items-center justify-center p-4">
          <Text class="text-[13px] leading-5 text-muted-foreground">Select an issue to see it here.</Text>
        </View>
      </If>
      <If when={group()}>
        <View testID="details:group" class="flex-1 items-center justify-center p-4">
          <Text class="text-center text-[13px] leading-5 text-muted-foreground">This is a group of issues. Select an issue to see it here.</Text>
        </View>
      </If>
      <If when={shownId() !== null}>
        <List
          ref={(node) => {
            list = node;
          }}
          testID="details:list"
          focusable
          accessibilityLabel="Issue details"
          class="flex-1 focus-visible:outline-2 focus-visible:outline-ring -outline-offset-2"
          contentClass="pb-4"
          each={items()}
          keyExtractor={(item) => item.key}
          estimatedItemSize={96}
        >
          {(item) => (
            <View selectable={item().kind !== "rel" && item().kind !== "pull"} class={item().kind === "rel" || item().kind === "pull" ? "" : "gap-3 pb-3"}>
              <If when={of(item(), "head")}>{(part) => <Head head={() => part().head} shortcuts={props.shortcuts} issues={props.issues} />}</If>
              <If when={of(item(), "state")}>{() => <State details={details} />}</If>
              <If when={of(item(), "changes")}>{(part) => <IssueChanges changes={props.issues.changes?.() as Changes} issueId={part().issueId} />}</If>
              <If when={of(item(), "notes")}>{(part) => <Notes lines={() => part().lines} />}</If>
              <If when={of(item(), "dates")}>{(part) => <Dates dates={() => part().dates} />}</If>
              <If when={of(item(), "facts")}>{(part) => <Facts row={() => part().row} />}</If>
              <If when={of(item(), "props")}>{(part) => <Props items={() => part().props} />}</If>
              <If when={relRow(item())}>{(part) => <RelationsRow row={part} shown={shown} />}</If>
              <If when={of(item(), "pulls")}>{(part) => <PullsTitle title={() => part().title} note={() => part().note} />}</If>
              <If when={of(item(), "pull")}>{(part) => <PullRow pull={() => part().pull} />}</If>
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
