// Which issue a change screen works on: the same one as "Open in Jira" (`o`). Each view gives its `targetId` (the shown issue while the keyboard
// focus is in the details, else the selected one) and its key. Only an issue that is saved and available can change: an issue that the pane
// shows but Rust says is not saved here (`notSavedText`) gives `null`, and so does an issue with no key.

import type { Shown } from "../issues/relations-state";
import type { Subject } from "./menu-context";

/** The issue a change screen would act on, or `null`. */
export function changeTarget(id: string | null, key: string | null, shown: Shown): Subject | null {
  if (id === null || key === null || key === "") return null;
  const notSaved = shown.id() === id ? shown.relations()?.subject.notSavedText : null;
  return notSaved === null || notSaved === undefined ? { id, key } : null;
}
