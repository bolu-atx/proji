// The drawing of the relation map (story 10.3), on a context that records what is drawn. The places come from the
// stand-in (`sample-map.ts`); the real ones are Rust's and are tested in ext/jira/tests/map_view.rs. These tests check
// what the drawing owns: cards outside the selected blocker chain dim, and the "blocks N" pill shows in its tone.

import type { CanvasRenderingContext2D } from "nsh";
import { expect, test } from "nsh/test";

import { NO_FILTERS } from "../issues/choices";
import { DIM } from "./map-draw-card";
import { drawMap, type MapScene } from "./map-draw";
import { createMapStandIn } from "./sample-map";

const WIDTH = 1200;
const HEIGHT = 800;

/** A context that keeps its state (with `save` and `restore`) and records each text with its color and alpha. */
function recorder() {
  const texts: { text: string; alpha: number; fill: string }[] = [];
  const fills: { fill: string; alpha: number }[] = [];
  const state: Record<string, unknown> = { globalAlpha: 1, fillStyle: "", strokeStyle: "", font: "", lineWidth: 1, textAlign: "left", textBaseline: "middle" };
  const stack: Record<string, unknown>[] = [];
  const methods: Record<string, (...args: unknown[]) => unknown> = {
    save: () => stack.push({ ...state }),
    restore: () => Object.assign(state, stack.pop()),
    measureText: (text) => ({ width: String(text).length * 6 }),
    fillText: (text) => texts.push({ text: String(text), alpha: state.globalAlpha as number, fill: String(state.fillStyle) }),
    fill: () => fills.push({ fill: String(state.fillStyle), alpha: state.globalAlpha as number }),
  };
  const cx = new Proxy(state, {
    get: (target, key: string) => (key in methods ? methods[key] : key in target ? target[key] : () => {}),
    set: (target, key: string, value) => {
      target[key] = value;
      return true;
    },
  });
  return { cx: cx as unknown as CanvasRenderingContext2D, texts, fills };
}

async function sceneFor(selected: string, pillTone?: "low" | "mid" | "high"): Promise<MapScene> {
  const { map } = createMapStandIn();
  const read = await map.prepare({ center: selected, scope: "group", closed: false, blocks: true, parents: true, others: true, filters: NO_FILTERS, hierarchy: "full", opened: [], folded: [] });
  if (pillTone !== undefined) for (const node of read.nodes) node.pillTone = pillTone;
  const camera = map.fit({ prepared: read.prepared, width: WIDTH, height: HEIGHT });
  const labels = map.labels({ prepared: read.prepared, zoom: camera.zoom });
  const chain = map.focus({ prepared: read.prepared, selected, edge: null }).chain;
  return { read, labels, camera, selected, chain, edge: null, lane: "epic:100" };
}

test("map drawing: cards outside the selected issue's blocker chain dim; the chain and the selected card stay in full color", async () => {
  const { cx, texts } = recorder();
  drawMap(cx, (name) => name, await sceneFor("151"), WIDTH, HEIGHT);
  const alphaOf = (text: string) => texts.find((one) => one.text === text)?.alpha;
  expect(alphaOf("APP-151")).toBe(1);
  expect(alphaOf("APP-144")).toBe(1);
  expect(alphaOf("APP-142")).toBe(DIM);
  expect(alphaOf("APP-133")).toBe(DIM);
  // The lane header and the column headers never dim.
  expect(alphaOf("Faster sync")).toBe(1);
  expect(alphaOf("Start now")).toBe(1);
});

test("map drawing: with the epic selected nothing dims", async () => {
  const { cx, texts } = recorder();
  drawMap(cx, (name) => name, await sceneFor("100"), WIDTH, HEIGHT);
  expect(texts.filter((one) => one.text.startsWith("APP-1") && one.alpha !== 1)).toEqual([]);
});

test("map drawing: the bottleneck pill shows its words, in warning and then in danger as it blocks more", async () => {
  const low = recorder();
  drawMap(low.cx, (name) => name, await sceneFor("144", "low"), WIDTH, HEIGHT);
  expect(low.texts.find((one) => one.text === "blocks 1")?.fill).toBe("warning");
  const high = recorder();
  drawMap(high.cx, (name) => name, await sceneFor("144", "high"), WIDTH, HEIGHT);
  expect(high.texts.find((one) => one.text === "blocks 1")?.fill).toBe("destructive");
  // Only APP-144 blocks open work, so only it has a pill.
  expect(high.texts.filter((one) => one.text.startsWith("blocks "))).toHaveLength(1);
});
