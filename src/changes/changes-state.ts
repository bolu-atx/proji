// The one controller of the change screens (stories 8.1 to 8.3 and 8.5): the status menu (`s`), the assignee menu (`a`), the label menu (`l`), the
// comment editor (`c`), the changes of the shown issue (pending, unclear, why one did not work) and the list of every open change. Rust owns every rule,
// check and sentence. This file owns what a person chose, and the order of the calls.
//
// Rules, each with a test:
// - WHICH ISSUE. A screen works on the same issue as "Open in Jira" (`options.target`): the shown issue when the keyboard focus is in the
//   details, else the selected one. It reads the target ONCE, when it opens, and keeps the ID. Nothing that happens later moves it.
// - ONE LISTENER. Rust keeps one `onChanges` listener for each session, and a stop clears the slot. So this file adds it once (`registered`), in one
//   place, and tells the window (`options.changed`): the window reads every view again. The views already show open changes (Rust's overlay):
//   TSX applies none.
// - LAYER. An open menu, editor or question is one layer: no action key works below it, and typing never runs an action.
// - NOTHING IS SENT AGAIN BY ITSELF. "Check again" asks Jira about a change that is unclear, only when a person presses it. "Close without
//   checking" asks Rust for its warning first, and sends the yes only when the person accepts. No button says "Retry".

import { batch, computed, effect, cleanup, signal, untracked } from "nsh";
import type { ChangeInfo, ChangesRead, WriteAnswer } from "jira";

import type { Layer } from "../shortcuts/action";
import { createAssigneeMenu } from "./assignee-state";
import { createComposer } from "./comment-state";
import { createLabelsMenu } from "./labels-state";
import { createParentMenu } from "./parent-state";
import { accepted, failure, type MenuContext, sentence, type Subject } from "./menu-context";
import type { ToastOptions } from "../toasts/toast-state";
import type { ChangesSession } from "./session";
import { createStatusMenu } from "./status-state";

/** The screens that the layer holds. `list` is the list of every open change. */
export type MenuKind = "status" | "assignee" | "labels" | "parent" | "comment" | "list";

/** The question before an unclear change is closed without a check. The words are Rust's. */
export interface CloseQuestion {
  localId: string;
  title: string;
  whatToDo: string;
}

/** What the controller needs from the window. */
export interface ChangesOptions {
  session: () => ChangesSession | null;
  /** The issue the actions work on, like "Open in Jira": `null` if the issue is not saved or has no key. Read once, when a screen opens. */
  target: () => Subject | null;
  /** Rust says the changes were updated: read every view again (the window does it). */
  changed: (revision: number) => void;
  openInJira: (key: string) => void;
  /** Shows an issue (the list of open changes). */
  showIssue: (id: string, key: string) => void;
  /** The key of an issue by ID, or `null`. */
  keyOf: (id: string) => Promise<string | null>;
  say: (text: string, options?: ToastOptions) => void;
}

/** The ID of the layer that every screen makes. The layer allows ONE action: "Post the comment" (Cmd+Enter). It is a global action that is enabled only while the
 * editor is open, because `find.searchJira` already has Cmd+Enter as a `dialog` action and the action checks refuse two actions with one key in one context. */
export const CHANGES_LAYER = "changes";

/** Makes the controller. Call it in a component: its effect ends with it. */
export function createChanges(options: ChangesOptions) {
  const menu = signal<MenuKind | null>(null);
  const revision = signal(0);
  const closing = signal<CloseQuestion | null>(null);
  const busy = signal<readonly string[]>([]);
  const results = signal<Readonly<Record<string, WriteAnswer>>>({});
  const pane = signal<ChangesRead | null>(null);
  const paneError = signal<string | null>(null);
  const list = signal<ChangesRead | null>(null);
  const listError = signal<string | null>(null);
  const listKeys = signal<Readonly<Record<string, string>>>({});
  let paneId: string | null = null;
  let paneSeq = 0;
  let listSeq = 0;
  let registered: ChangesSession | null = null;
  let stop: (() => void) | null = null;

  const closeMenu = () => {
    const was = untracked(menu);
    if (was === null) return;
    batch(() => {
      menu.set(null);
      closing.set(null);
    });
    status.closed();
    assignee.closed();
    labels.closed();
    parent.closed();
    comment.closed();
    listSeq++;
  };
  const ctx: MenuContext = {
    session: options.session,
    close: closeMenu,
    openInJira: (key) => {
      closeMenu();
      options.openInJira(key);
    },
    answered(answer, title) {
      if (accepted(answer)) options.say(sentence(answer), { title });
      void readPane();
      if (untracked(menu) === "list") void readList();
    },
    say: options.say,
  };
  const status = createStatusMenu(ctx);
  const assignee = createAssigneeMenu(ctx);
  const labels = createLabelsMenu(ctx);
  const parent = createParentMenu(ctx);
  const comment = createComposer(ctx);

  // ---- the changes of the shown issue, and of every issue ------------------------------------------------

  async function readPane() {
    const session = options.session();
    const id = paneId;
    const mine = ++paneSeq;
    if (session === null || id === null) {
      batch(() => {
        pane.set(null);
        paneError.set(null);
      });
      return;
    }
    try {
      const read = await session.readChanges(id);
      if (mine !== paneSeq || id !== paneId || read.issueId !== id) return; // another issue, or an older ask
      batch(() => {
        pane.set(read);
        paneError.set(null);
      });
    } catch (error) {
      if (mine === paneSeq) paneError.set(failure(error));
    }
  }

  async function readList() {
    const session = options.session();
    if (session === null) return;
    const mine = ++listSeq;
    try {
      const read = await session.readChanges("");
      if (mine !== listSeq || untracked(menu) !== "list") return;
      batch(() => {
        list.set(read);
        listError.set(null);
      });
      for (const change of read.changes) {
        if (untracked(listKeys)[change.issueId] !== undefined) continue;
        void options.keyOf(change.issueId).then((key) => {
          if (key !== null && mine === listSeq) listKeys.update((now) => ({ ...now, [change.issueId]: key }));
        });
      }
    } catch (error) {
      if (mine === listSeq) listError.set(failure(error));
    }
  }

  // While changes go to a real site (story 8.6), Rust's words say which site and project: in the title bar and in each change menu.
  const real = signal<{ note: string; badge: string } | null>(null);
  function refreshReal() {
    const here = untracked(options.session)?.changesAvailable();
    real.set(here?.note !== undefined && here.note !== null && here.badge !== undefined && here.badge !== null ? { note: here.note, badge: here.badge } : null);
  }

  // ONE listener for the session. A second `onChanges` would replace the first in Rust, and the first stop would clear the second.
  effect(() => {
    const session = options.session();
    if (session === null || registered === session) return;
    untracked(() => {
      stop?.();
      registered = session;
      refreshReal();
      stop = session.onChanges((event) => {
        revision.set(event.revision);
        refreshReal(); // Rust found another permission than the one shown here
        options.changed(event.revision);
        void readPane();
        if (untracked(menu) === "list") void readList();
      });
    });
  });
  cleanup(() => {
    stop?.();
    stop = null;
    paneSeq++;
    listSeq++;
  });

  // ---- per-change buttons -----------------------------------------------------------------------------------

  const mark = (id: string, on: boolean) => busy.update((now) => (on ? [...now, id] : now.filter((one) => one !== id)));
  function remember(id: string, answer: WriteAnswer) {
    results.update((now) => ({ ...now, [id]: answer }));
  }
  const firstOf = (read: ChangesRead | null, want: (one: ChangeInfo) => boolean): ChangeInfo | null => read?.changes.find(want) ?? null;
  const canCheckOf = (one: ChangeInfo) => one.canCheck && !untracked(busy).includes(one.localId);
  const canCancelOf = (one: ChangeInfo) => one.canCancel && !untracked(busy).includes(one.localId);
  const canCloseOf = (one: ChangeInfo) => one.canClose && !untracked(busy).includes(one.localId);

  async function run(localId: string, call: (session: ChangesSession) => Promise<WriteAnswer>) {
    const session = options.session();
    if (session === null || untracked(busy).includes(localId)) return;
    mark(localId, true);
    try {
      const answer = await call(session);
      remember(localId, answer);
      // Rust's typed question: ONLY the warning before closing without a check asks here. Any other refusal is
      // a plain answer, shown in its own words; a word is never compared.
      if (answer.kind === "needsConfirmation" && answer.question === "close") {
        closing.set({ localId, title: answer.title, whatToDo: answer.whatToDo });
      }
    } catch (error) {
      remember(localId, { kind: "notSent", issueId: "", title: "The request did not finish", whatToDo: failure(error), screenName: "The request did not finish", unavailable: false, question: null });
    } finally {
      mark(localId, false);
      void readPane();
      if (untracked(menu) === "list") void readList();
    }
  }

  const controls = {
    /** Opens a screen for the target issue (`list` needs none). */
    open(kind: MenuKind) {
      if (untracked(menu) !== null || untracked(closing) !== null) return;
      refreshReal();
      if (kind === "list") {
        batch(() => {
          menu.set("list");
          list.set(null);
          listError.set(null);
        });
        void readList();
        return;
      }
      const target = options.target();
      if (target === null) return;
      menu.set(kind);
      if (kind === "status") status.open(target);
      else if (kind === "assignee") assignee.open(target);
      else if (kind === "labels") labels.open(target);
      else if (kind === "parent") parent.open(target);
      else comment.open(target);
    },
    close: closeMenu,
    /** Esc, one step: a question says no, the editor saves its draft and then closes, another screen closes. */
    escape() {
      const kind = untracked(menu);
      if (untracked(closing) !== null) controls.cancelClose();
      else if (kind === "comment") void comment.requestClose(); // with its question open, a "no" to the question
      else closeMenu();
    },
    /** "Check again": asks Jira about an unclear change. For the action: the first change of the shown issue that can be checked. */
    check(localId?: string) {
      const id = localId ?? firstOf(untracked(pane), canCheckOf)?.localId;
      if (id !== undefined) void run(id, (session) => session.checkChange(id));
    },
    /** "Cancel the change": only a queued one, and only if its turn has not come. Rust says which, and the notice repeats it: the change may be gone from
     * the screen by then. */
    cancel(localId?: string) {
      const id = localId ?? firstOf(untracked(pane), canCancelOf)?.localId;
      const session = options.session();
      if (id === undefined || session === null || untracked(busy).includes(id)) return;
      mark(id, true);
      void session
        .cancelChange(id)
        .then(
          (answer) => options.say(sentence(answer)),
          (error) => options.say(`${failure(error)}. The change may still be sent.`),
        )
        .then(() => {
          mark(id, false);
          void readPane();
          if (untracked(menu) === "list") void readList();
        });
    },
    /** "Close without checking": first Rust's warning, as a question with Cancel in focus. Nothing is closed until the yes. */
    askClose(localId?: string) {
      const id = localId ?? firstOf(untracked(pane), canCloseOf)?.localId;
      if (id !== undefined) void run(id, (session) => session.closeUnclearChange(id, false));
    },
    /** The yes to the warning. A question that is not about closing asks nothing here. */
    confirmClose() {
      const now = untracked(closing);
      if (now === null) return;
      closing.set(null);
      void run(now.localId, (session) => session.closeUnclearChange(now.localId, true));
    },
    cancelClose() {
      closing.set(null);
    },
    /** "Dismiss": removes the message of a change that did not work. */
    dismiss(localId?: string) {
      const id = localId ?? firstOf(untracked(pane), (one) => one.message !== null && one.message !== undefined)?.localId;
      const session = options.session();
      if (id === undefined || session === null || untracked(busy).includes(id)) return;
      mark(id, true);
      void session
        .dismissChangeMessage(id)
        .catch(() => false)
        .then(() => {
          mark(id, false);
          void readPane();
          if (untracked(menu) === "list") void readList();
        });
    },
    /** The list of open changes: shows an issue, and closes the list first. */
    showIssue(id: string) {
      const key = untracked(listKeys)[id] ?? "";
      closeMenu();
      options.showIssue(id, key);
    },
  };

  /** The layer that an open screen makes. While it is open, no action key works below it. */
  const layer = computed<Layer | null>(() => (menu() === null && closing() === null ? null : { id: CHANGES_LAYER, allow: ["changes.post", "changes.escape"] }));

  return {
    controls,
    layer,
    /** While changes go to a real site: Rust's words for the menus and the title bar, else `null`. */
    real: real as () => { note: string; badge: string } | null,
    /** Looks again, after Settings allowed or turned off changes. */
    refreshReal,
    menu: menu as () => MenuKind | null,
    closing: closing as () => CloseQuestion | null,
    status,
    assignee,
    labels,
    parent,
    comment,
    revision: revision as () => number,
    busy: busy as () => readonly string[],
    results: results as () => Readonly<Record<string, WriteAnswer>>,
    /** The shown issue's changes. */
    pane: pane as () => ChangesRead | null,
    paneError: paneError as () => string | null,
    /** Every open change. */
    list: list as () => ChangesRead | null,
    listError: listError as () => string | null,
    listKeys: listKeys as () => Readonly<Record<string, string>>,
    /** The issue whose changes the pane shows: the window sets it when the shown issue changes. */
    watch(id: string | null) {
      if (id === paneId) return;
      paneId = id;
      pane.set(null);
      void readPane();
    },
    /** Whether the actions can run: an issue to act on. */
    hasTarget: () => options.target() !== null,
    canCheck: () => firstOf(pane(), canCheckOf) !== null,
    canClose: () => firstOf(pane(), canCloseOf) !== null,
    canCancel: () => firstOf(pane(), canCancelOf) !== null,
    canDismiss: () => firstOf(pane(), (one) => one.message !== null && one.message !== undefined) !== null,
    /** Saves the comment draft now (the issue or the view changes, the window closes). */
    flush: () => comment.flush(),
  };
}

/** The controller of the change screens. */
export type Changes = ReturnType<typeof createChanges>;
