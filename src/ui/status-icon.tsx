import { Image } from "nsh";

import done from "./status-icons/done.svg";
import progress from "./status-icons/progress.svg";
import todo from "./status-icons/todo.svg";
import unknown from "./status-icons/unknown.svg";

// Our own status icons (src/ui/status-icons/), drawn in one color and tinted with the status
// tokens. The shape tells the category too, so color is not the only sign: an empty ring, a ring
// half full, a ring with a check, a dashed ring. Class names are written out so that `nsh build`
// can check them.
const LOOK = {
  todo: { src: todo, tint: "tint-status-todo" },
  progress: { src: progress, tint: "tint-status-progress" },
  done: { src: done, tint: "tint-status-done" },
  unknown: { src: unknown, tint: "tint-muted-foreground" },
} as const;

/** The status category of a row, as Rust says it (`StatusKind`). */
export type StatusKindName = keyof typeof LOOK;

/** A 14 point status icon. It is hidden from screen readers: the row's name has the status. */
export function StatusIcon(props: { kind: StatusKindName }) {
  return <Image src={LOOK[props.kind].src} accessibilityElementsHidden class={`size-3.5 ${LOOK[props.kind].tint}`} />;
}
