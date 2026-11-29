// How a key of the action list is shown. Every label comes from `keymap.label`, except `?`.

import { keymap } from "nsh";

import { parseKey } from "./keystroke";

/** One label for each keystroke of a key, such as `["G", "I"]` for `g i` and `["⌘K"]` for `mod+k`.
 * NSH shows `shift+/` as `⇧/`. People know it as `?`. */
export function keyLabels(key: string): string[] {
  const parsed = parseKey(key);
  if ("error" in parsed) throw new Error(`invalid key "${key}": ${parsed.error}`);
  return parsed.strokes.map((stroke) => (stroke === "shift+/" ? "?" : keymap.label(stroke)));
}

/** A key as a sentence for screen readers: `G then I`, `⌘K`. */
export function keyDescription(key: string): string {
  return keyLabels(key).join(" then ");
}
