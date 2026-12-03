// Made-up details for tests and screenshots. In the app, Rust makes every one of these values, with
// every text (`ext/jira/src/detail_view.rs`, with Rust tests). All names and texts are made up.

import type { BodyView, CommentView, DetailsView, Mark, Property, PullRequestView } from "jira";

/** A body with Markdown to show. */
export const text = (markdown: string): BodyView => ({ state: "text", markdown, note: null });
/** A body with nothing to show and Rust's sentence. */
export const note = (state: "empty" | "unknown" | "large", sentence: string): BodyView => ({ state, markdown: "", note: sentence });

const mark = (kind: Mark["kind"], extra: Partial<Mark> = {}): Mark => ({ kind, status: "unknown", level: "unknown", initials: "", tone: 1, ...extra });
/** The marks of the made-up people. */
const PEOPLE: Record<string, Mark> = {
  "Ada Example": mark("person", { initials: "AE", tone: 1 }),
  "Sam Sample": mark("person", { initials: "SS", tone: 2 }),
  Unassigned: mark("nobody"),
};
export const personMark = (name: string): Mark => PEOPLE[name] ?? mark("unknownPerson");

/** The mark of the same property when Jira did not send it. */
export const unknownMark = (property: Property): Mark | null => (property.id === "priority" ? mark("priority") : property.id === "reporter" ? mark("unknownPerson") : null);

/** The properties of a typical issue. `known: false` is a property that Jira did not send. */
export function sampleProperties(extra: readonly Property[] = []): Property[] {
  const known = (id: string, label: string, value: string, of: Mark | null = null): Property => ({ id, label, value, known: true, mark: of });
  return [
    known("type", "Type", "Story"),
    known("status", "Status", "In Progress", mark("status", { status: "progress" })),
    known("priority", "Priority", "High", mark("priority", { level: "high" })),
    known("assignee", "Assignee", "Ada Example", personMark("Ada Example")),
    known("reporter", "Reporter", "Sam Sample", personMark("Sam Sample")),
    known("labels", "Labels", "sync, data"),
    { id: "versions", label: "Fix versions", value: "Unknown", known: false, mark: null },
    known("created", "Created", "Nov 2, 09:00"),
    known("updated", "Updated", "Nov 28, 09:30"),
    known("due", "Due", "Dec 4"),
    ...extra,
  ];
}

/** One comment. */
export function sampleComment(id: string, author: string, markdown: string, dateText = "Nov 27, 14:05"): CommentView {
  return { id, author, mark: personMark(author), dateText, body: text(markdown) };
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
    pullRequestsTitle: null,
    pullRequests: [],
    pullRequestsNote: null,
    ...extra,
  };
}

/** A pull request row, as Rust would make it (story 4.6). Made-up data. */
export function samplePull(number: number, title: string, state: PullRequestView["state"] = "open"): PullRequestView {
  const stateText = state[0]!.toUpperCase() + state.slice(1);
  return {
    url: `https://github.com/example/app/pull/${number}`,
    title,
    state,
    stateText,
    placeText: `example/app #${number}`,
    dateText: "Updated Dec 3",
    screenName: `Pull request: ${title}. ${stateText}. example/app #${number}. Opens on GitHub.`,
  };
}
