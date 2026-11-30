// The choices of the shown fields (story 7.4): what is saved, what has room and what is said.
import { expect, test } from "nsh/test";

import { cardHeight, CARD_H } from "../boards/sizes";
import { DEFAULT_SHOWN, fitting, parseShown, shownText, spokenName } from "./fields";

const ALL = { assignee: true, due: true, labels: true };
const NONE = { assignee: false, due: false, labels: false };

test("nothing saved or a bad value gives the screens as they were, field by field", () => {
  expect(DEFAULT_SHOWN.issues).toEqual({ assignee: false, due: false, labels: true });
  expect(DEFAULT_SHOWN.planning).toEqual(NONE);
  expect(DEFAULT_SHOWN.sprint).toEqual({ assignee: true, due: false, labels: false });
  for (const bad of [undefined, null, "", "{", "[1]", "7", "x".repeat(200)]) expect(parseShown(bad, "sprint")).toEqual(DEFAULT_SHOWN.sprint);
  expect(parseShown(JSON.stringify({ due: true, assignee: "no" }), "sprint")).toEqual({ assignee: true, due: true, labels: false });
  expect(parseShown(shownText(ALL), "planning")).toEqual(ALL);
});

test("a column shows only if the titles keep their room: an added column hides before the labels", () => {
  expect(fitting(ALL, 0)).toEqual(NONE); // not measured yet
  expect(fitting(ALL, 559)).toEqual(NONE);
  expect(fitting(ALL, 560)).toEqual({ assignee: false, due: false, labels: true });
  expect(fitting(ALL, 671)).toEqual({ assignee: false, due: false, labels: true });
  expect(fitting(ALL, 672)).toEqual({ assignee: true, due: false, labels: true }); // the list of a window 1280 points wide
  expect(fitting(ALL, 783)).toEqual({ assignee: true, due: false, labels: true });
  expect(fitting({ ...ALL, labels: false }, 560)).toEqual({ ...NONE, assignee: true });
  expect(fitting(ALL, 784)).toEqual(ALL);
  expect(fitting(DEFAULT_SHOWN.issues, 560)).toEqual(DEFAULT_SHOWN.issues); // the labels alone, as before
  expect(fitting(DEFAULT_SHOWN.issues, 559)).toEqual(NONE);
  expect(fitting({ ...NONE, due: true }, 2000)).toEqual({ ...NONE, due: true }); // never a field that was not chosen
});

test("the name of a row adds the words of the chosen fields only", () => {
  const words = { assignee: "Assignee: Ada.", due: "No due date." };
  expect(spokenName("APP-1, Title.", NONE, words)).toBe("APP-1, Title.");
  expect(spokenName("APP-1, Title.", ALL, words)).toBe("APP-1, Title. Assignee: Ada. No due date.");
  expect(spokenName("APP-1, Title.", { ...NONE, due: true }, words)).toBe("APP-1, Title. No due date.");
});

test("every card has one height, which grows by a line for the due date and for the labels", () => {
  expect(cardHeight(NONE)).toBe(CARD_H);
  expect(cardHeight({ ...NONE, assignee: true })).toBe(CARD_H);
  expect(cardHeight({ ...NONE, due: true })).toBe(CARD_H + 20);
  expect(cardHeight(ALL)).toBe(CARD_H + 40);
});
