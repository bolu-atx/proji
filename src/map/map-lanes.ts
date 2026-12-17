// The lanes a person opened or folded on the relation map (story 10.3). Rust decides each lane's default and lays the
// map out; TSX only keeps the person's choices and sends them with the next prepare. This file decides one toggle.

/** The person's choices: lane IDs to open and to fold, whatever Rust's default. */
export interface LaneChoices {
  opened: readonly string[];
  folded: readonly string[];
}

/** The choices after one toggle of lane `id`, which the last read shows as `openInRead`. A choice not yet laid out (a
 * prepare still runs) wins over the read, so a quick second toggle undoes the first. */
export function toggleLaneChoice(id: string, openInRead: boolean, now: LaneChoices): LaneChoices {
  const open = now.folded.includes(id) ? false : now.opened.includes(id) ? true : openInRead;
  const without = (list: readonly string[]) => list.filter((other) => other !== id);
  return open ? { opened: without(now.opened), folded: [...without(now.folded), id] } : { opened: [...without(now.opened), id], folded: without(now.folded) };
}
