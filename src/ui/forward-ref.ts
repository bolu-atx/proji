/** Gives a shared control's node to its caller. Never write `ref={props.ref}`: when the caller's `ref` is an
 * expression that gives `undefined`, NSH assigns the node to `props.ref`, which has no setter, and the app throws. */
export function forwardRef<T>(props: { ref?: T | ((node: T) => void) }): (node: T) => void {
  return (node) => {
    const ref = props.ref;
    if (typeof ref === "function") (ref as (node: T) => void)(node);
  };
}
