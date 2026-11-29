// Made-up details for tests and screenshots. In the app, Rust makes every one of these values, with
// every text (`ext/jira/src/detail_view.rs`, with Rust tests). All names and texts are made up.

import type { BodyView, CommentView, DetailsView, Property } from "jira";

/** A body with Markdown to show. */
export const text = (markdown: string): BodyView => ({ state: "text", markdown, note: null });
/** A body with nothing to show and Rust's sentence. */
export const note = (state: "empty" | "unknown" | "large", sentence: string): BodyView => ({ state, markdown: "", note: sentence });

/** The properties of a typical issue. `known: false` is a property that Jira did not send. */
export function sampleProperties(extra: readonly Property[] = []): Property[] {
  const known = (id: string, label: string, value: string): Property => ({ id, label, value, known: true });
  return [
    known("type", "Type", "Story"),
    known("status", "Status", "In Progress"),
    known("priority", "Priority", "High"),
    known("assignee", "Assignee", "Ada Example"),
    known("reporter", "Reporter", "Sam Sample"),
    known("labels", "Labels", "sync, data"),
    { id: "versions", label: "Fix versions", value: "Unknown", known: false },
    known("created", "Created", "Nov 2, 09:00"),
    known("updated", "Updated", "Nov 28, 09:30"),
    known("due", "Due", "Dec 4"),
    ...extra,
  ];
}

/** One comment. */
export function sampleComment(id: string, author: string, markdown: string, dateText = "Nov 27, 14:05"): CommentView {
  return { id, author, dateText, body: text(markdown) };
}

/** `count` comments with made-up text. */
export function manyComments(count: number): CommentView[] {
  return Array.from({ length: count }, (_, at) => sampleComment(String(1000 + at), at % 2 === 0 ? "Ada Example" : "Sam Sample", `Comment number ${at + 1}. The retry works after the second try.`));
}

const DESCRIPTION = [
  "The nightly sync reads **every** project and saves the issues in one step.",
  "",
  "- Keep the selected issue after a refresh",
  "- Say what failed, and keep the saved details",
  "",
  "See [the plan](https://example.test/plan) for the order of the work.",
].join("\n");

/** The details of one issue, as Rust would make them. `extra` replaces fields. */
export function sampleDetails(issueId: string, extra: Partial<DetailsView> = {}): DetailsView {
  const comments = extra.comments ?? [sampleComment("1", "Ada Example", "I can reproduce this on the staging site."), sampleComment("2", "Sam Sample", "Fixed in the next build.", "Nov 28, 08:12")];
  return {
    issueId,
    updatedText: "Updated at 09:30",
    properties: sampleProperties(),
    description: text(DESCRIPTION),
    commentsTitle: comments.length === 0 ? "No comments" : comments.length === 1 ? "1 comment" : `${comments.length} comments`,
    comments,
    ...extra,
  };
}
