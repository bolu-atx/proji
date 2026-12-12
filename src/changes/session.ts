// What the screens for changes to Jira need from a `Session` (stories 8.1 to 8.3). They are members of the
// session, not of a module, so a test that replaces `Library.open` replaces all of them and none can reach a
// real file or a Jira site. Every rule, check and sentence is Rust's (`ext/jira/src/writes_view.rs`,
// `sync/engine/writes*.rs`). TSX draws, passes input and keeps the order of the calls.

import type { AllowedChanges, ChangesAvailable, ChangesEvent, ChangesRead, DraftRead, DraftSaved, IssueMoveRequest, LabelChoices, MoveAnswer, ParentChoices, PeoplePage, QuitQuestion, WriteAnswer } from "jira";

/** The members of `Session` that the change screens call. */
export interface ChangesSession {
  /** Rust keeps ONE listener for each session: call it once (`changes-state.ts` does, in one place). */
  onChanges(listener: (value: ChangesEvent) => void): () => void;
  /** Whether changes can be made here (a local test server, or a real site with a permission), and the words about a real site. Read only: it
   * decides nothing about sending. */
  changesAvailable(): ChangesAvailable;
  /** The changes of one issue, or (empty ID) every open one. No network. */
  readChanges(issueId: string): Promise<ChangesRead>;
  allowedStatusChanges(issueId: string): Promise<AllowedChanges>;
  changeStatus(issueId: string, list: number, changeId: string): Promise<WriteAnswer>;
  /** Moves or ranks issues on a board, for a local test server only (story 8.4). One answer with a result for each issue. */
  moveIssues(request: IssueMoveRequest): Promise<MoveAnswer>;
  /** The status changes that lead one issue into a board column. Send the chosen one with `changeStatus` and the same list number. */
  columnMoves(issueId: string, statusIds: string[]): Promise<AllowedChanges>;
  searchPeople(issueId: string, query: string, startAt: number): Promise<PeoplePage>;
  /** The assignee menu opened: a choice must fit the assignee that is shown now. No network. */
  assigneeMenuOpened(issueId: string): Promise<void>;
  assignIssue(issueId: string, accountId: string): Promise<WriteAnswer>;
  assignToMe(issueId: string): Promise<WriteAnswer>;
  unassignIssue(issueId: string): Promise<WriteAnswer>;
  /** The labels that can be chosen for an issue, from the saved issues, in the order to draw them. No network. */
  labelChoices(issueId: string, query: string): Promise<LabelChoices>;
  /** Adds or removes ONE label. */
  changeLabel(issueId: string, label: string, add: boolean): Promise<WriteAnswer>;
  /** The issues that can be the parent of an issue (one level above it), from the saved issues, in the order to draw them. No network (story 8.12). */
  parentChoices(issueId: string, query: string): Promise<ParentChoices>;
  /** Sets the parent of one issue, or clears it with `null`. */
  changeParent(issueId: string, parentId: string | null): Promise<WriteAnswer>;
  saveDraft(issueId: string, text: string, editNo: number): Promise<DraftSaved>;
  readDraft(issueId: string): Promise<DraftRead>;
  postComment(issueId: string, acceptUnchecked: boolean, acceptRepost: boolean): Promise<WriteAnswer>;
  checkChange(localId: string): Promise<WriteAnswer>;
  /** Cancels a queued change, if its turn has not come. The answer says which. */
  cancelChange(localId: string): Promise<WriteAnswer>;
  /** The person chose to quit: no queued change is sent from now on. It never waits. */
  stopQueue(): void;
  /** What to ask before proji quits, or nothing. It never waits for a save. */
  quitQuestion(): QuitQuestion | null | undefined;
  closeUnclearChange(localId: string, warningAccepted: boolean): Promise<WriteAnswer>;
  dismissChangeMessage(localId: string): Promise<boolean>;
}
