// The keystrokes that the list accepts must be keystrokes that NSH accepts, and the reserved ones
// must be the ones that NSH rejects. A mismatch would crash the app at start.

import { keymap } from "nsh";
import { expect, test } from "nsh/test";

import { KEY_NAMES, parseKey, RESERVED } from "./keystroke";
import { keyLabels } from "./labels";

// NSH decides what it rejects, not us. This binds every key name with every set of modifiers
// (16 sets), and the rejected ones must be exactly `RESERVED`. The list check and the sequence
// code both use `RESERVED`.
test("NSH rejects exactly the keystrokes in RESERVED, with every set of modifiers", () => {
  const mods = ["mod", "ctrl", "alt", "shift"];
  const sets: string[][] = [[]];
  for (const mod of mods) for (const set of [...sets]) sets.push([...set, mod]);
  expect(sets.length).toBe(16);
  const rejected: string[] = [];
  let bound = 0;
  for (const set of sets) {
    for (const key of KEY_NAMES) {
      const stroke = [...set, key].join("+"); // `mod`, `ctrl`, `alt`, `shift` is the canonical order
      try {
        keymap.bind(stroke, () => {})();
        bound++;
      } catch {
        rejected.push(stroke);
      }
    }
  }
  expect(bound).toBeGreaterThan(1300);
  expect(rejected.sort()).toEqual([...RESERVED].sort());
});

test("keys come in a canonical form", () => {
  expect(parseKey("shift+mod+K".toLowerCase())).toEqual({ strokes: ["mod+shift+k"] });
  expect(parseKey("g i")).toEqual({ strokes: ["g", "i"] });
});

test("labels come from NSH, and shift+/ shows as ?", () => {
  expect(keyLabels("g i")).toEqual(["G", "I"]);
  expect(keyLabels("mod+k")).toEqual(["⌘K"]);
  expect(keyLabels("mod+/")).toEqual(["⌘/"]);
  expect(keyLabels("mod+\\")).toEqual(["⌘\\"]);
  expect(keyLabels("shift+/")).toEqual(["?"]);
  expect(keyLabels("mod+shift+c")).toEqual(["⇧⌘C"]);
  expect(keyLabels("escape")).toEqual(["⎋"]);
});
