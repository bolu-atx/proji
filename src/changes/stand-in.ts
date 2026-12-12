// A stand-in for the change members of a `Session`, for tests and the screenshot app. It answers from made-up
// data, records every call, and lets a test hold or fail a call. It sends nothing, reads no file and imports no
// value from "jira" (`scripts/check-app-opens.py` checks that). The comment text of a call is never recorded
// as text: a call keeps only its length, so a test failure never prints it.

import type { AllowedChanges, ChangeInfo, ChangesAvailable, ChangesEvent, ChangesRead, DraftRead, DraftSaved, IssueMoveRequest, LabelChoices, LabelRow, MoveAnswer, ParentChoices, ParentRow, PeoplePage, PersonRow, QuitQuestion, WriteAnswer } from "jira";

import type { ChangesSession } from "./session";

/** One call, in order. A draft's text is only its length. */
export type ChangesCall =
  | { name: "readChanges"; issueId: string }
  | { name: "allowedStatusChanges"; issueId: string }
  | { name: "changeStatus"; issueId: string; list: number; changeId: string }
  | { name: "moveIssues"; issues: string[]; toPlace: string }
  | { name: "columnMoves"; issueId: string; statusIds: string[] }
  | { name: "searchPeople"; issueId: string; query: string; startAt: number }
  | { name: "assigneeMenuOpened"; issueId: string }
  | { name: "assignIssue"; issueId: string; accountId: string }
  | { name: "assignToMe"; issueId: string }
  | { name: "unassignIssue"; issueId: string }
  | { name: "labelChoices"; issueId: string; query: string }
  | { name: "changeLabel"; issueId: string; label: string; add: boolean }
  | { name: "parentChoices"; issueId: string; query: string }
  | { name: "changeParent"; issueId: string; parentId: string | null }
  | { name: "saveDraft"; issueId: string; length: number; editNo: number }
  | { name: "readDraft"; issueId: string }
  | { name: "postComment"; issueId: string; acceptUnchecked: boolean; acceptRepost: boolean }
  | { name: "checkChange"; localId: string }
  | { name: "cancelChange"; localId: string }
  | { name: "stopQueue" }
  | { name: "closeUnclearChange"; localId: string; warningAccepted: boolean }
  | { name: "dismissChangeMessage"; localId: string };

/** What a test can script. Each member may return a promise that the test holds or rejects. */
export interface ChangesScript {
  available?: ChangesAvailable;
  allowed?: (issueId: string) => AllowedChanges | Promise<AllowedChanges>;
  changeStatus?: (issueId: string, list: number, changeId: string) => WriteAnswer | Promise<WriteAnswer>;
  moveIssues?: (request: IssueMoveRequest) => MoveAnswer | Promise<MoveAnswer>;
  columnMoves?: (issueId: string, statusIds: string[]) => AllowedChanges | Promise<AllowedChanges>;
  people?: (issueId: string, query: string, startAt: number) => PeoplePage | Promise<PeoplePage>;
  assign?: (issueId: string, target: string) => WriteAnswer | Promise<WriteAnswer>;
  labels?: (issueId: string, query: string) => LabelChoices | Promise<LabelChoices>;
  changeLabel?: (issueId: string, label: string, add: boolean) => WriteAnswer | Promise<WriteAnswer>;
  parents?: (issueId: string, query: string) => ParentChoices | Promise<ParentChoices>;
  changeParent?: (issueId: string, parentId: string | null) => WriteAnswer | Promise<WriteAnswer>;
  readDraft?: (issueId: string) => DraftRead | Promise<DraftRead>;
  saveDraft?: (issueId: string, length: number, editNo: number) => DraftSaved | Promise<DraftSaved>;
  postComment?: (issueId: string, acceptUnchecked: boolean, acceptRepost: boolean) => WriteAnswer | Promise<WriteAnswer>;
  readChanges?: (issueId: string) => ChangesRead | Promise<ChangesRead>;
  check?: (localId: string) => WriteAnswer | Promise<WriteAnswer>;
  cancel?: (localId: string) => WriteAnswer | Promise<WriteAnswer>;
  /** What quitting asks. Plain data, so that a test of the real app can give it too. */
  quit?: QuitQuestion;
  close?: (localId: string, warningAccepted: boolean) => WriteAnswer | Promise<WriteAnswer>;
}

export const answer = (issueId: string, kind: WriteAnswer["kind"], title = "Done", whatToDo = "The change was made.", more: Partial<WriteAnswer> = {}): WriteAnswer => ({
  kind,
  issueId,
  title,
  whatToDo,
  screenName: title,
  unavailable: false,
  localId: null,
  question: null,
  ...more,
});

export const person = (accountId: string, label: string, more: Partial<PersonRow> = {}): PersonRow => ({ accountId, label, screenName: label, selectable: true, sameName: false, ...more });

export const labelRow = (label: string, on = false, more: Partial<LabelRow> = {}): LabelRow => {
  const action = on ? "Remove" : more.new === true ? "Add as a new label" : "Add";
  return { label, on, new: false, action, screenName: `${action} the label ${label}`, ...more };
};

/** Two labels on the issue and two more saved ones. The real order and rules are Rust's (`writes_labels.rs`): this keeps only what a screen test needs. */
function sampleLabels(issueId: string, query: string): LabelChoices {
  const typed = query.trim();
  const found = (label: string) => label.toLowerCase().includes(typed.toLowerCase());
  const on = ["backend", "frontend"].filter(found).map((label) => labelRow(label, true));
  const off = ["front-page", "urgent"].filter(found).map((label) => labelRow(label));
  const made = typed !== "" && !["backend", "frontend", "front-page", "urgent"].includes(typed) ? [labelRow(typed, false, { new: true })] : [];
  const rows = typed === "" ? [...on, ...off] : [...off, ...made, ...on];
  return { issueId, query, rows, more: false, newProblem: null, text: null };
}

export const parentRow = (parentId: string | null, key: string, more: Partial<ParentRow> = {}): ParentRow => ({
  parentId,
  key,
  summary: parentId === null ? null : `Epic ${key}`,
  current: false,
  screenName: parentId === null ? "Remove the parent" : `Set the parent to ${key}`,
  ...more,
});

/** "No parent" and two epics, the first one the parent now. The real rows and rules are Rust's (`writes_parent.rs`): this keeps only what a screen test needs. */
function sampleParents(issueId: string, query: string): ParentChoices {
  const typed = query.trim().toLowerCase();
  const rows = [parentRow(null, "No parent"), parentRow("5000", "APP-50", { current: true, screenName: "APP-50 is the parent now" }), parentRow("5001", "APP-51")].filter(
    (row) => typed === "" || row.key.toLowerCase().includes(typed) || (row.summary ?? "").toLowerCase().includes(typed),
  );
  return { issueId, query, rows, more: false, blocked: null, text: null };
}

const stateText = (state: ChangeInfo["state"]): string => {
  if (state === "unclear") return "Unclear: not known whether Jira made this change";
  if (state === "queued") return "Pending: waiting for its turn";
  if (state === "saved" || state === "sending") return "Pending: waiting for Jira";
  return "Done";
};

export const change = (localId: string, issueId: string, field: ChangeInfo["field"], state: ChangeInfo["state"], more: Partial<ChangeInfo> = {}): ChangeInfo => ({
  localId,
  issueId,
  field,
  state,
  stateText: stateText(state),
  screenName: `${field} change, ${state}`,
  shownText: field === "comment" ? null : "Done",
  message: null,
  canCheck: state === "unclear",
  canClose: state === "unclear",
  canCancel: state === "queued",
  ...more,
});

/** The made-up world of the stand-in. */
export function createChangesStandIn(script: ChangesScript = {}) {
  const calls: ChangesCall[] = [];
  const listeners = new Set<(value: ChangesEvent) => void>();
  let revision = 0;
  let listNo = 0;
  /** The draft by issue: its text and edit number, as Rust keeps them. */
  const drafts = new Map<string, { text: string; editNo: number }>();
  const open: ChangeInfo[] = [];
  let available: ChangesAvailable = script.available ?? { available: true, text: null };

  const session: ChangesSession = {
    onChanges(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    changesAvailable: () => available,
    readChanges(issueId) {
      calls.push({ name: "readChanges", issueId });
      if (script.readChanges !== undefined) return Promise.resolve(script.readChanges(issueId));
      return Promise.resolve({ issueId: issueId === "" ? null : issueId, changes: open.filter((one) => issueId === "" || one.issueId === issueId), problem: null });
    },
    allowedStatusChanges(issueId) {
      calls.push({ name: "allowedStatusChanges", issueId });
      if (script.allowed !== undefined) return Promise.resolve(script.allowed(issueId));
      listNo++;
      return Promise.resolve({
        issueId,
        list: listNo,
        currentStatusId: "1",
        text: null,
        changes: [
          { id: "21", name: "Start progress", toId: "2", toName: "In Progress", toCategory: "indeterminate", canChoose: true, openInJira: false, reason: null },
          { id: "31", name: "Done", toId: "3", toName: "Done", toCategory: "done", canChoose: true, openInJira: false, reason: null },
          { id: "41", name: "Needs a reason", toId: "4", toName: "Blocked", toCategory: "indeterminate", canChoose: false, openInJira: true, reason: "This change needs more fields. Open the issue in Jira." },
        ],
      });
    },
    changeStatus(issueId, list, changeId) {
      calls.push({ name: "changeStatus", issueId, list, changeId });
      return Promise.resolve(script.changeStatus === undefined ? answer(issueId, "done") : script.changeStatus(issueId, list, changeId));
    },
    moveIssues(request) {
      calls.push({ name: "moveIssues", issues: request.issues, toPlace: request.toPlace });
      if (script.moveIssues !== undefined) return Promise.resolve(script.moveIssues(request));
      return Promise.resolve({
        outcome: "done" as const,
        localId: null,
        summary: "Issues moved",
        title: "Issues moved",
        whatToDo: "Every issue is where you sent it.",
        screenName: "Issues moved",
        issues: request.issues.map((issueId) => ({
          issueId,
          kind: "done" as const,
          title: "Moved",
          whatToDo: "The issue is where you sent it.",
          screenName: "Issue moved",
        })),
        laterNotSent: false,
        requestsSent: 1,
        unavailable: false,
      });
    },
    columnMoves(issueId, statusIds) {
      calls.push({ name: "columnMoves", issueId, statusIds });
      if (script.columnMoves !== undefined) return Promise.resolve(script.columnMoves(issueId, statusIds));
      listNo++;
      return Promise.resolve({
        issueId,
        list: listNo,
        currentStatusId: "1",
        text: null,
        changes: [
          { id: "21", name: "Start progress", toId: "2", toName: "In Progress", toCategory: "indeterminate", canChoose: true, openInJira: false, reason: null },
        ],
      });
    },
    searchPeople(issueId, query, startAt) {
      calls.push({ name: "searchPeople", issueId, query, startAt });
      if (script.people !== undefined) return Promise.resolve(script.people(issueId, query, startAt));
      return Promise.resolve({ issueId, query, startAt, people: [person("a1", "Ada Lovelace"), person("a2", "Bo Chen")], hasMore: false, nextStart: startAt + 2, stale: false, text: null });
    },
    assigneeMenuOpened(issueId) {
      calls.push({ name: "assigneeMenuOpened", issueId });
      return Promise.resolve();
    },
    assignIssue(issueId, accountId) {
      calls.push({ name: "assignIssue", issueId, accountId });
      return Promise.resolve(script.assign === undefined ? answer(issueId, "done") : script.assign(issueId, accountId));
    },
    assignToMe(issueId) {
      calls.push({ name: "assignToMe", issueId });
      return Promise.resolve(script.assign === undefined ? answer(issueId, "done") : script.assign(issueId, "me"));
    },
    unassignIssue(issueId) {
      calls.push({ name: "unassignIssue", issueId });
      return Promise.resolve(script.assign === undefined ? answer(issueId, "done") : script.assign(issueId, "nobody"));
    },
    labelChoices(issueId, query) {
      calls.push({ name: "labelChoices", issueId, query });
      return Promise.resolve(script.labels === undefined ? sampleLabels(issueId, query) : script.labels(issueId, query));
    },
    changeLabel(issueId, label, add) {
      calls.push({ name: "changeLabel", issueId, label, add });
      return Promise.resolve(script.changeLabel === undefined ? answer(issueId, "done") : script.changeLabel(issueId, label, add));
    },
    parentChoices(issueId, query) {
      calls.push({ name: "parentChoices", issueId, query });
      return Promise.resolve(script.parents === undefined ? sampleParents(issueId, query) : script.parents(issueId, query));
    },
    changeParent(issueId, parentId) {
      calls.push({ name: "changeParent", issueId, parentId });
      return Promise.resolve(script.changeParent === undefined ? answer(issueId, "done") : script.changeParent(issueId, parentId));
    },
    saveDraft(issueId, text, editNo) {
      calls.push({ name: "saveDraft", issueId, length: text.length, editNo });
      // Rust (store/outbox/drafts.rs `save_draft`): a higher number replaces the draft. An equal number is `saved` only if the text is the same too, and
      // keeps the old text; a lower one, or an equal one with other text, is `stale`.
      const kept = drafts.get(issueId);
      const higher = kept === undefined || editNo > kept.editNo;
      const same = kept !== undefined && kept.editNo === editNo && kept.text === text;
      if (script.saveDraft !== undefined) {
        return Promise.resolve(script.saveDraft(issueId, text.length, editNo)).then((saved) => {
          if (saved.saved && higher) drafts.set(issueId, { text, editNo });
          return saved;
        });
      }
      if (!higher && !same) return Promise.resolve({ issueId, saved: false, editNo: kept!.editNo, stale: true, tooLong: false, text: "A newer edit is saved already." });
      if (higher) drafts.set(issueId, { text, editNo });
      return Promise.resolve({ issueId, saved: true, editNo, stale: false, tooLong: false, text: null });
    },
    readDraft(issueId) {
      calls.push({ name: "readDraft", issueId });
      if (script.readDraft !== undefined) return Promise.resolve(script.readDraft(issueId));
      const kept = drafts.get(issueId);
      return Promise.resolve({ issueId, text: kept?.text ?? "", editNo: kept?.editNo ?? 0, problem: null });
    },
    postComment(issueId, acceptUnchecked, acceptRepost) {
      calls.push({ name: "postComment", issueId, acceptUnchecked, acceptRepost });
      if (script.postComment !== undefined) {
        // Rust deletes the draft in the commit that saves `Done`, only if its edit number is the posted one (docs/architecture.md, outbox rules).
        const posted = drafts.get(issueId)?.editNo;
        return Promise.resolve(script.postComment(issueId, acceptUnchecked, acceptRepost)).then((got) => {
          if (got.kind === "done" && posted !== undefined && drafts.get(issueId)?.editNo === posted) drafts.delete(issueId);
          return got;
        });
      }
      // Story 8.10: Rust queues the post and keeps the draft until the post is done.
      return Promise.resolve(answer(issueId, "queued", "Saved. It will be sent soon", "You can keep working. Until it is sent, you can cancel it."));
    },
    checkChange(localId) {
      calls.push({ name: "checkChange", localId });
      return Promise.resolve(script.check === undefined ? answer("", "unclear", "Still not known", "The check could not tell.") : script.check(localId));
    },
    cancelChange(localId) {
      calls.push({ name: "cancelChange", localId });
      return Promise.resolve(script.cancel === undefined ? answer("", "notSent", "Cancelled", "Nothing was sent.") : script.cancel(localId));
    },
    quitQuestion: () => script.quit ?? null,
    stopQueue() {
      calls.push({ name: "stopQueue" });
    },
    closeUnclearChange(localId, warningAccepted) {
      calls.push({ name: "closeUnclearChange", localId, warningAccepted });
      return Promise.resolve(script.close === undefined ? answer("", "closed", "Closed", "The result was never known.") : script.close(localId, warningAccepted));
    },
    dismissChangeMessage(localId) {
      calls.push({ name: "dismissChangeMessage", localId });
      return Promise.resolve(true);
    },
  };

  return {
    session,
    calls,
    /** The names of the calls, in order. */
    names: () => calls.map((call) => call.name),
    /** The draft that Rust would keep for an issue. */
    draft: (issueId: string) => drafts.get(issueId),
    /** Every draft's text by issue ID (a test only: the calls never keep a text). */
    allDrafts: () => Object.fromEntries([...drafts].map(([id, kept]) => [id, kept.text])),
    /** Puts a draft where `readDraft` finds it. */
    setDraft: (issueId: string, text: string, editNo: number) => void drafts.set(issueId, { text, editNo }),
    /** The open changes `readChanges` answers with. */
    open,
    /** The changes were updated: listeners hear a new number. `now` is what `changesAvailable` answers from then on. */
    fire(now: ChangesAvailable = available) {
      available = now;
      revision++;
      for (const listener of listeners) listener({ revision });
    },
    /** How many listeners are on. Rust keeps one: the app must add exactly one. */
    listeners: () => listeners.size,
  };
}

export type ChangesStandIn = ReturnType<typeof createChangesStandIn>;
