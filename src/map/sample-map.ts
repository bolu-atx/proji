// A stand-in for Rust's `RelationMap` (story 10.1), for the headless tests and the screenshot app. It answers from one
// made-up map with fixed places, and records every prepare. The real rules (scope, limit, layout, pins, words) are Rust's
// and are tested in ext/jira/tests/map_view.rs; the hit tests here only follow the same camera so that a test can press a
// node where it is drawn.

import type { MapCamera, MapEdgeView, MapNodeView, MapQuery, MapRead, NodeKind } from "jira";

import type { RelationMapLike } from "./map-state";
import { createTuningStandIn } from "./sample-tuning";

const UNIT = 22;
const BOX_H = 24;

interface SampleNode {
  id: string;
  key: string;
  title: string;
  state: NodeKind;
  x: number;
  y: number;
}

const NODES: readonly SampleNode[] = [
  { id: "100", key: "APP-100", title: "Faster sync", state: "other", x: -6, y: 0 },
  { id: "120", key: "APP-120", title: "Store issues by ID", state: "done", x: -2, y: 6 },
  { id: "133", key: "APP-133", title: "Show sync errors", state: "blocked", x: 6, y: 6 },
  { id: "142", key: "APP-142", title: "Keep the selected issue", state: "other", x: 0, y: 1 },
  { id: "144", key: "APP-144", title: "Test with reordered rows", state: "ready", x: 2, y: -4 },
  { id: "151", key: "APP-151", title: "Retry after a rate limit", state: "blocked", x: 6, y: 0 },
  { id: "160", key: "APP-160", title: "Fix a typo in settings", state: "ready", x: 12, y: 10 },
  { id: "110", key: "APP-110", title: "New navigation", state: "other", x: 12, y: -6 },
];
/** The connected group of APP-100. APP-160 and APP-110 are only in the project. APP-142 is at the middle of the group, where a fitted camera puts the canvas centre. */
const GROUP = ["100", "120", "133", "142", "144", "151"];
const EDGES: readonly { from: string; to: string; look: MapEdgeView["look"]; words: string }[] = [
  { from: "100", to: "142", look: "parent", words: "APP-100 is the parent of APP-142" },
  { from: "100", to: "151", look: "parent", words: "APP-100 is the parent of APP-151" },
  { from: "144", to: "151", look: "blocks", words: "APP-144 blocks APP-151" },
  { from: "120", to: "133", look: "blocks", words: "APP-120 blocks APP-133" },
  { from: "151", to: "133", look: "other", words: "APP-151 relates to APP-133" },
];
const BLOCKERS: Record<string, string[]> = { "151": ["144"], "133": ["120"] };

/** The stand-in, and what it was asked. */
export function createMapStandIn() {
  const queries: MapQuery[] = [];
  const pins = new Map<string, { x: number; y: number }>();
  let prepared = 0;
  let current: { nodes: SampleNode[]; read: MapRead } | null = null;
  const tuning = createTuningStandIn();

  const place = (node: SampleNode) => pins.get(node.id) ?? { x: node.x, y: node.y };
  const label = (node: SampleNode, zoom: number) => (zoom >= 0.8 ? `${node.key} ${node.title}` : zoom >= 0.35 ? node.key : "");
  const width = (text: string) => (text === "" ? 0 : text.length * 7 + 20);
  const point = (camera: MapCamera, x: number, y: number, w: number, h: number) => ({ x: (x - camera.x) * camera.zoom * UNIT + w / 2, y: (y - camera.y) * camera.zoom * UNIT + h / 2 });

  function readOf(nodes: SampleNode[], query: MapQuery, center: string | null): MapRead {
    const ids = nodes.map((node) => node.id);
    const edges = EDGES.filter((edge) => ids.includes(edge.from) && ids.includes(edge.to) && (edge.look === "blocks" ? query.blocks : edge.look === "parent" ? query.parents : query.others)).map(
      (edge): MapEdgeView => ({ from: ids.indexOf(edge.from), to: ids.indexOf(edge.to), look: edge.look, arrowTo: edge.look === "blocks", arrowFrom: false, words: edge.words }),
    );
    const views = nodes.map((node): MapNodeView => {
      const at = place(node);
      const pinned = pins.has(node.id);
      return { id: node.id, key: node.key, title: node.title, state: node.state, stateWord: node.state, x: at.x, y: at.y, pinned, spoken: `${node.key} ${node.title}.${pinned ? " Pinned." : ""}` };
    });
    const scope = query.scope === "project" || center === null ? "project" : "group";
    const centerNode = NODES.find((node) => node.id === center);
    return {
      prepared,
      revision: 1,
      project: "1",
      title: "Apps",
      scope,
      scopeText: scope === "group" && centerNode !== undefined ? `Connected to ${centerNode.key}` : "Project Apps",
      countText: `${nodes.length} issues, ${edges.length} links`,
      moreText: null,
      aloneText: nodes.length === 1 && edges.length === 0 && scope === "group" ? `${nodes[0]!.key} has no parent, child, blocker or other link to show.` : null,
      loopText: null,
      empty: nodes.length === 0 ? { kind: "noMatches", text: "No issues on the map match the filters." } : null,
      center: center !== null && ids.includes(center) ? center : null,
      nodes: views,
      edges,
      ready: ids.includes("144") ? [{ id: "144", text: "APP-144 Test with reordered rows" }] : [],
      bottlenecks: ids.includes("144") ? [{ id: "144", text: "APP-144 Test with reordered rows · blocks 1 open issue" }] : [],
      chains: ids.includes("151") ? [{ title: "APP-100 Faster sync", text: "APP-144 → APP-151", ids: ["144", "151"] }] : [],
      strip: ids.includes("144") ? ["144"] : [],
      readyNone: "Nothing is ready.",
      bottlenecksNone: "No issue blocks open work.",
      filters: {
        active: query.filters.labels.length + query.filters.epics.length > 0,
        chips: query.filters.labels.map((id) => ({ kind: "label" as const, id, text: `Label: ${id}`, missing: false, name: `Remove the filter Label: ${id}` })),
        kinds: (["label", "epic"] as const).map((kind) => {
          const chosen = kind === "label" ? query.filters.labels.length : query.filters.epics.length;
          return { kind, title: kind === "label" ? "Label" : "Epic", chosen, chosenText: chosen === 0 ? "" : `${chosen} chosen`, name: kind === "label" ? "Label" : "Epic" };
        }),
        clearText: "Clear filters",
      },
    };
  }

  const at = (n: number) => current!.nodes[n]!;
  const ofPrepared = (number: number) => (current !== null && current.read.prepared === number ? current : null);

  const map: RelationMapLike = {
    layoutSettings: tuning.layoutSettings,
    loadLayout: tuning.loadLayout,
    tune: tuning.tune,
    prepare(query) {
      queries.push(query);
      prepared++;
      const center = query.center ?? null;
      const filtered = query.filters.labels.length > 0 || query.filters.epics.length > 0;
      const ids = filtered ? [] : query.scope === "project" || center === null ? NODES.map((node) => node.id) : GROUP.includes(center) ? GROUP : [center];
      const nodes = NODES.filter((node) => ids.includes(node.id));
      current = { nodes, read: readOf(nodes, query, center) };
      return Promise.resolve(current.read);
    },
    labels(request) {
      const now = ofPrepared(request.prepared);
      const texts = now?.nodes.map((node) => label(node, request.zoom)) ?? [];
      return { stale: now === null, level: "", texts, widths: texts.map(width), height: BOX_H, scale: request.zoom * UNIT };
    },
    nodeAt(request) {
      const now = ofPrepared(request.prepared);
      if (now === null) return null;
      const hit = now.nodes.find((node) => {
        const p = point(request.camera, place(node).x, place(node).y, request.width, request.height);
        const half = Math.max(width(label(node, request.camera.zoom)) / 2, 8);
        return Math.abs(request.x - p.x) <= half && Math.abs(request.y - p.y) <= BOX_H / 2;
      });
      return hit?.id ?? null;
    },
    edgeAt(request) {
      const now = ofPrepared(request.prepared);
      if (now === null) return null;
      const found = now.read.edges.findIndex((edge) => {
        const a = point(request.camera, place(at(edge.from)).x, place(at(edge.from)).y, request.width, request.height);
        const b = point(request.camera, place(at(edge.to)).x, place(at(edge.to)).y, request.width, request.height);
        const t = Math.max(0, Math.min(1, ((request.x - a.x) * (b.x - a.x) + (request.y - a.y) * (b.y - a.y)) / ((b.x - a.x) ** 2 + (b.y - a.y) ** 2 || 1)));
        return Math.hypot(request.x - (a.x + t * (b.x - a.x)), request.y - (a.y + t * (b.y - a.y))) <= 5;
      });
      return found < 0 ? null : found;
    },
    focus(request) {
      const now = ofPrepared(request.prepared);
      const node = now?.nodes.find((one) => one.id === request.selected);
      const ids = now?.nodes.map((one) => one.id) ?? [];
      return {
        stale: now === null,
        chain: (BLOCKERS[request.selected ?? ""] ?? []).map((id) => ids.indexOf(id)).filter((n) => n >= 0),
        card:
          node === undefined
            ? null
            : { id: node.id, key: node.key, title: node.title, lines: [`State: ${node.state}`], links: EDGES.filter((edge) => edge.from === node.id || edge.to === node.id).map((edge) => edge.words), pulls: node.id === "142" ? { tone: "open", label: "", tip: "1 pull request, open" } : null, spoken: `${node.key} ${node.title}.` },
        edgeWords: request.edge === null || request.edge === undefined ? null : (now?.read.edges[request.edge]?.words ?? null),
      };
    },
    step(request) {
      const now = ofPrepared(request.prepared);
      if (now === null) return { stale: true, select: null, edge: null, note: null };
      const ids = now.nodes.map((node) => node.id);
      const n = ids.indexOf(request.selected ?? "");
      if (request.kind === "next" || request.kind === "previous") {
        const by = request.kind === "next" ? 1 : -1;
        const next = n < 0 ? (by === 1 ? 0 : ids.length - 1) : (n + by + ids.length) % ids.length;
        return { stale: false, select: ids[next] ?? null, edge: null, note: null };
      }
      if (n < 0) return { stale: false, select: null, edge: null, note: "Select an issue on the map first." };
      const mine = now.read.edges.map((edge, i) => (edge.from === n || edge.to === n ? i : -1)).filter((i) => i >= 0);
      if (mine.length === 0) return { stale: false, select: request.selected ?? null, edge: null, note: "No links on the map." };
      const was = mine.indexOf(request.edge ?? -1);
      const by = request.kind === "nextEdge" ? 1 : -1;
      const pick = was < 0 ? (by === 1 ? 0 : mine.length - 1) : (was + by + mine.length) % mine.length;
      return { stale: false, select: request.selected ?? null, edge: mine[pick]!, note: null };
    },
    fit(request) {
      const now = ofPrepared(request.prepared);
      if (now === null || now.nodes.length === 0) return { x: 0, y: 0, zoom: 1 };
      const xs = now.nodes.map((node) => place(node).x);
      const ys = now.nodes.map((node) => place(node).y);
      const spanX = Math.max(...xs) - Math.min(...xs) + 8;
      const spanY = Math.max(...ys) - Math.min(...ys) + 4;
      const zoom = Math.min(1.5, Math.max(0.1, Math.min(request.width / (spanX * UNIT), request.height / (spanY * UNIT))));
      return { x: (Math.max(...xs) + Math.min(...xs)) / 2, y: (Math.max(...ys) + Math.min(...ys)) / 2, zoom };
    },
    zoom(request) {
      const zoom = Math.min(4, Math.max(0.1, request.camera.zoom * request.factor));
      const before = { x: (request.x - request.width / 2) / (request.camera.zoom * UNIT) + request.camera.x, y: (request.y - request.height / 2) / (request.camera.zoom * UNIT) + request.camera.y };
      return { x: before.x - (request.x - request.width / 2) / (zoom * UNIT), y: before.y - (request.y - request.height / 2) / (zoom * UNIT), zoom };
    },
    pin(request) {
      const now = ofPrepared(request.at.prepared);
      if (now === null || !now.nodes.some((node) => node.id === request.id)) return null;
      const { camera, x, y, width: w, height: h } = request.at;
      pins.set(request.id, { x: (x - w / 2) / (camera.zoom * UNIT) + camera.x, y: (y - h / 2) / (camera.zoom * UNIT) + camera.y });
      now.read = { ...now.read, nodes: now.read.nodes.map((node) => (node.id === request.id ? { ...node, ...pins.get(request.id)!, pinned: true, spoken: `${node.key} ${node.title}. Pinned.` } : node)) };
      return now.read;
    },
    unpin(request) {
      const now = ofPrepared(request.prepared);
      if (now === null) return Promise.resolve(null);
      pins.delete(request.id);
      const sample = NODES.find((node) => node.id === request.id);
      now.read = { ...now.read, nodes: now.read.nodes.map((node) => (node.id === request.id && sample !== undefined ? { ...node, x: sample.x, y: sample.y, pinned: false, spoken: `${node.key} ${node.title}.` } : node)) };
      return Promise.resolve(now.read);
    },
  };

  return { map, queries, tuning };
}
