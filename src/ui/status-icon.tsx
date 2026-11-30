import { Image } from "nsh";

import done from "../../assets/icons/circle-check.svg";
import progress from "../../assets/icons/contrast.svg";
import todo from "../../assets/icons/circle.svg";
import unknown from "../../assets/icons/circle-dashed.svg";

// Lucide icons (assets/icons/), tinted with the status tokens. The shape tells the category too, so
// color is not the only sign: an empty circle, a circle with a half circle inside, a circle with a
// check, a dashed circle. Class names are written out so that `nsh build` can check them.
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
