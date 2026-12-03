// Sprint grouped by person (story 7.7), with the stand-in. The order of the people, the counts and the keyboard targets are Rust's
// (`agile_view/people.rs`, `agile/board.rs`, with Rust tests). These tests check the choice, the headings, the keys and the scrolling.

import { expect, test } from "nsh/test";

import { createStandIn, openPlanning, openSprint, selectedCard, viaPalette, type ListApp } from "./bridge-driver";
import { CARD_GAP, CARD_H, PERSON_H } from "./sizes";
import { sampleWorld } from "./stand-in";

const ADA = "person:0:Ada Lovelace";
const ON = { "sprint.person.7": "on" };

/** A board whose first lane has `each` cards for each of four people. In the sprint's order the people take turns. */
function tallWorld(each = 5) {
  const world = sampleWorld();
  const names = ["Ada", "Bo", "Cy", "Di"];
  const ids = Array.from({ length: each * names.length }, (_, at) => String(100 + at));
  ids.forEach((id, at) => {
    const name = names[at % names.length]!;
    world.issues[id] = { ...world.issues["6"]!, id, key: `APP-${id}`, title: `Card ${id}`, column: 0, assignee: { id: `u-${name}`, name } };
  });
  world.sprints[0]!.issues = ids;
  return { world, ids, order: names.flatMap((_, person) => ids.filter((__, at) => at % names.length === person)) };
}

/** Whether a view of the first lane shows in full. */
function inView(app: ListApp, id: string): boolean {
  const view = app.layout(`id:${id}`);
  const list = app.layout("id:list:0");
  return view !== null && list !== null && view.y >= list.y - 1 && view.y + view.height <= list.y + list.height + 1;
}
const chosen = (app: ListApp, ids: string[]) => ids.find((id) => app.shows(`id:card:${id}`) && app.accessibility(`id:card:${id}`)?.selected === true);

test("the Display menu groups Sprint by person and back, keeps its own choice, and leaves Planning alone", async () => {
  const { app } = await openSprint();
  expect(app.shows(`id:${ADA}`)).toBe(false);
  const selected = selectedCard(app);
  await app.keyboard.press("d");
  await app.waitFor("id:display-menu");
  await app.press("label:Group by person");
  await app.waitFor(`id:${ADA}`);
  expect(app.accessibility(`id:${ADA}`)?.name).toBe("Ada Lovelace, 1 issue");
  expect(selectedCard(app)).toBe(selected);
  await app.waitUntil(() => app.storage()["sprint.person.7"] === "on");
  expect(app.storage()["planning.person.7"]).toBeUndefined();
  await app.press("label:Group by person");
  await app.waitUntil(() => !app.shows(`id:${ADA}`) && app.storage()["sprint.person.7"] === "off");
});

test("the palette runs the same action in Sprint, and Planning's choice does not group Sprint", async () => {
  const { app } = await openSprint({ storage: { "planning.person.7": "on" } });
  expect(app.shows(`id:${ADA}`)).toBe(false);
  await viaPalette(app, "Turn Group by person on or off");
  await app.waitFor(`id:${ADA}`);
  app.dispose();
  const planning = await openPlanning({ storage: ON });
  expect(planning.app.shows("id:row:person:sprint:1:Ada Lovelace")).toBe(false);
});

test("the keys skip the headings, every step shows the whole card, and a person's first card shows with its heading", async () => {
  const { world, order } = tallWorld();
  const { app } = await openSprint({ width: 1600, height: 700, storage: ON, stand: createStandIn({ boards: { world } }) });
  await app.waitFor("id:person:0:Ada");
  expect(chosen(app, order)).toBe(order[0]);
  for (const id of order.slice(1)) {
    await app.keyboard.press("j");
    await app.waitUntil(() => chosen(app, order) === id && inView(app, `card:${id}`));
  }
  for (const id of order.slice(0, -1).reverse()) {
    await app.keyboard.press("k");
    await app.waitUntil(() => chosen(app, order) === id && inView(app, `card:${id}`));
    const person = world.issues[id]!.assignee!.name;
    if (order.indexOf(id) % 5 === 0) await app.waitUntil(() => inView(app, `person:0:${person}`));
  }
});

test("a step to a card that already shows in full does not scroll: a heading counts with its own height", async () => {
  const { world, order } = tallWorld();
  let close = 0;
  // Two heights, 40 points apart: in one of them less than 90 points (a card less a heading) are free below the last whole card. It must
  // not start at the top of the lane: there a needless scroll would go above the top, so it would change nothing and hide the fault.
  for (const height of [860, 900]) {
    const { app } = await openSprint({ width: 1600, height, storage: ON, stand: createStandIn({ boards: { world } }) });
    await app.waitFor("id:person:0:Ada");
    const go = async (key: string, to: number) => {
      await app.keyboard.press(key);
      await app.waitUntil(() => chosen(app, order) === order[to] && inView(app, `card:${order[to]}`));
    };
    for (let to = 1; to <= 11; to++) await go("j", to);
    for (let to = 10; to >= 2; to--) await go("k", to);
    await app.wait(100);
    const list = app.layout("id:list:0")!;
    const first = app.layout(`id:card:${order[2]}`)!;
    expect(Math.abs(first.y - list.y)).toBeLessThan(2); // Ada's third card is at the top: the lane is scrolled
    // A row is the card and the gap under it, and the list reveals whole rows: a card counts only with its gap.
    const list0 = app.layout("id:list:0")!;
    const whole = order.slice(0, 11).filter((id) => {
      const card = app.layout(`id:card:${id}`);
      return card !== null && card.y >= list0.y - 1 && card.y + card.height + CARD_GAP <= list0.y + list0.height + 1;
    });
    const last = order.indexOf(whole.at(-1)!);
    expect(last).toBeGreaterThanOrEqual(5); // Bo's first card or a later one: below Bo's heading
    const end = app.layout(`id:card:${order[last]}`)!;
    if (list.y + list.height - (end.y + end.height + CARD_GAP) < CARD_H - PERSON_H) close++;
    for (let to = 3; to <= last; to++) await go("j", to);
    await app.wait(100);
    expect({ height, y: app.layout(`id:card:${order[2]}`)?.y }).toEqual({ height, y: first.y });
    // Not disposed here: the app still sends its last snapshots to the test.
  }
  expect(close).toBeGreaterThan(0); // else this test proves nothing
});

test("the selected card is shown again when the grouping moves it far down and back, also with taller cards", async () => {
  const { world, ids, order } = tallWorld();
  const card = ids[3]!; // Di's first card: the 4th one, and the 16th one while grouped, with four headings above it
  expect(order.indexOf(card)).toBe(15);
  for (const fields of [{ assignee: true, due: false, labels: false }, { assignee: true, due: true, labels: true }]) {
    const storage = { "sprint.fields.7": JSON.stringify(fields) };
    const { app } = await openSprint({ width: 1600, height: 700, storage, stand: createStandIn({ boards: { world } }) });
    for (let step = 0; step < 3; step++) await app.keyboard.press("j");
    await app.waitUntil(() => chosen(app, ids) === card && inView(app, `card:${card}`));
    await viaPalette(app, "Turn Group by person on or off");
    await app.waitUntil(() => chosen(app, ids) === card && inView(app, `card:${card}`) && inView(app, "person:0:Di"));
    await viaPalette(app, "Turn Group by person on or off");
    await app.waitUntil(() => !app.shows("id:person:0:Di") && chosen(app, ids) === card && inView(app, `card:${card}`));
    app.dispose();
  }
});

test("when a change of grouping failed and was undone, a later background update does not scroll the board", async () => {
  const { world, order } = tallWorld();
  const { app, stand } = await openSprint({ width: 1600, height: 700, storage: ON, stand: createStandIn({ boards: { world } }) });
  await app.waitFor("id:person:0:Ada");
  await stand.gate({ fail: true });
  await app.keyboard.press("d");
  await app.waitFor("id:display-menu");
  for (const choice of ["off", "on"]) {
    await app.press("label:Group by person");
    await app.waitUntil(() => app.storage()["sprint.person.7"] === choice);
    await app.wait(200); // the read fails: the cards on screen stay as they are
  }
  await app.keyboard.press("escape");
  await stand.gate({ fail: false });
  expect(app.shows("id:person:0:Ada")).toBe(true);
  await app.scroll("id:list:0", 600); // away from the selected card
  await app.wait(1500); // the user's scrolling is over
  expect(inView(app, `card:${order[0]}`)).toBe(false);
  const shows = order.find((id) => inView(app, `card:${id}`))!;
  const before = app.layout(`id:card:${shows}`)!.y;
  await stand.bump(); // a background update
  await app.wait(500);
  expect(app.layout(`id:card:${shows}`)?.y).toBe(before);
});

test("a grouped card can still move to another column, and the limits and counts are as before", async () => {
  const plain = await openSprint();
  const words = (app: ListApp) => ["lane-count:0", "lane-limit:0", "lane-count:1"].map((id) => app.accessibility(`id:${id}`)?.name);
  const before = words(plain.app);
  plain.app.dispose();
  const { app } = await openSprint({ storage: ON });
  await app.waitFor(`id:${ADA}`);
  expect(words(app)).toEqual(before);
  expect(selectedCard(app)).toBe("1");
  await app.keyboard.press("m");
  await app.waitFor("id:column-columns");
  expect(app.shows("label:Move to Doing")).toBe(true);
});
