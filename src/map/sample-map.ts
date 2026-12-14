// A stand-in for Rust's `RelationMap` (stories 10.1 and 10.3), for the headless tests. It answers from one made-up map
// with fixed places, and records every prepare. The real rules (scope, hierarchy, lanes, limit, layout, words) are Rust's
// and are tested in ext/jira/tests/map_view.rs; the hit tests here only follow the same camera and headers so that a test
// can press a card or a lane header where it is drawn.

import type { MapCamera, MapColumn, MapEdgeView, MapLane, MapNodeView, MapQuery, MapRead, NodeKind } from "jira";

import type { RelationMapLike } from "./map-state";

const CARD_W = 216;
const CARD_H = 56;
const COLUMN_W = 304;
const ROW = 76;
const LANE_HEADER = 200;
const COLUMN_HEADER = 32;

interface SampleNode {
  id: string;
  key: string;
  title: string;
  state: NodeKind;
  /** The lane ID; `head` marks the epic that heads it. */
  lane: string;
  head?: boolean;
  column: number;
  row: number;
}

const NODES: readonly SampleNode[] = [
  { id: "100", key: "APP-100", title: "Faster sync", state: "other", lane: "epic:100", head: true, column: 0, row: 0 },
  { id: "110", key: "APP-110", title: "New navigation", state: "other", lane: "none", column: 0, row: 1 },
  { id: "120", key: "APP-120", title: "Store issues by ID", state: "done", lane: "epic:100", column: 2, row: 0 },
  { id: "133", key: "APP-133", title: "Show sync errors", state: "blocked", lane: "epic:100", column: 0, row: 2 },
  { id: "142", key: "APP-142", title: "Keep the selected issue", state: "other", lane: "epic:100", column: 0, row: 1 },
  { id: "144", key: "APP-144", title: "Test with reordered rows", state: "ready", lane: "epic:100", column: 0, row: 0 },
  { id: "151", key: "APP-151", title: "Retry after a rate limit", state: "blocked", lane: "epic:100", column: 1, row: 0 },
  { id: "160", key: "APP-160", title: "Fix a typo in settings", state: "ready", lane: "none", column: 0, row: 0 },
];
/** The connected group of APP-100. APP-160 and APP-110 are only in the project. */
const GROUP = ["100", "120", "133", "142", "144", "151"];
const LANES = [
  { id: "epic:100", key: "APP-100", name: "Faster sync", head: "100", rows: 3, summary: "5 issues · 2 blocked · 20% done", progress: 0.2 },
  { id: "none", key: "", name: "No epic", head: null, rows: 2, summary: "2 issues · 0 blocked · 0% done", progress: 0 },
];
const EDGES: readonly { from: string; to: string; look: MapEdgeView["look"]; words: string }[] = [
  { from: "100", to: "142", look: "parent", words: "APP-100 is the parent of APP-142" },
  { from: "100", to: "151", look: "parent", words: "APP-100 is the parent of APP-151" },
  { from: "144", to: "151", look: "blocks", words: "APP-144 blocks APP-151" },
  { from: "120", to: "133", look: "blocks", words: "APP-120 blocks APP-133" },
  { from: "151", to: "133", look: "other", words: "APP-151 relates to APP-133" },
];
/** Each node's blocker chain, upstream and downstream. */
const CHAIN: Record<string, string[]> = { "151": ["144"], "144": ["151"], "133": ["120"], "120": ["133"] };
const WORDS: Record<string, string> = { full: "Full tree", stories: "No subtasks", blockers: "Blockers only" };

/** The stand-in, and what it was asked. */
export function createMapStandIn() {
  const queries: MapQuery[] = [];
  let prepared = 0;
  let current: { read: MapRead } | null = null;

  const point = (camera: MapCamera, x: number, y: number, w: number, h: number) => ({ x: (x - camera.x) * camera.zoom + w / 2, y: (y - camera.y) * camera.zoom + h / 2 });
  const level = (zoom: number) => (zoom >= 0.75 ? "title" : zoom >= 0.4 ? "key" : "dot");

  function readOf(query: MapQuery, center: string | null): MapRead {
    const scope = query.scope === "project" || center === null ? "project" : "group";
    const filtered = query.filters.labels.length > 0 || query.filters.epics.length > 0;
    const inScope = filtered ? [] : scope === "project" ? NODES.map((node) => node.id) : GROUP.includes(center ?? "") ? GROUP : center !== null ? [center] : [];
    const hierarchy = query.hierarchy in WORDS ? query.hierarchy : "full";
    const banded = hierarchy !== "blockers";
    const centerLane = NODES.find((node) => node.id === center)?.lane ?? null;
    const isOpen = (id: string) => !query.folded.includes(id) && (query.opened.includes(id) || scope === "group" || id === centerLane);
    const usedLanes = LANES.filter((lane) => NODES.some((node) => node.lane === lane.id && inScope.includes(node.id)));
    let top = 0;
    const lanes: MapLane[] = banded
      ? usedLanes.map((lane) => {
          const open = isOpen(lane.id);
          const height = open ? Math.max(112, lane.rows * ROW + 48) : 44;
          const view: MapLane = { id: lane.id, head: lane.head !== null && inScope.includes(lane.head) ? lane.head : null, key: lane.key, name: lane.name, counts: lane.summary.split(" · ").slice(0, 2).join(" · "), doneText: lane.summary.split(" · ")[2]!, progress: lane.progress, summary: lane.summary, open, top, height, spoken: `${lane.key} ${lane.name}. ${open ? "Open" : "Folded"}.` };
          top += height;
          return view;
        })
      : [];
    const laneOf = (node: SampleNode) => lanes.find((lane) => lane.id === node.lane);
    const shown = NODES.filter((node) => inScope.includes(node.id) && (!banded || laneOf(node)?.open === true || node.head === true));
    const ids = shown.map((node) => node.id);
    const views = shown.map((node, n): MapNodeView => {
      const lane = laneOf(node);
      const head = banded && node.head === true;
      const laneIndex = LANES.findIndex((one) => one.id === node.lane);
      const y = banded ? (lane?.top ?? 0) + 24 + CARD_H / 2 + node.row * ROW : (laneIndex * 3 + node.row) * ROW;
      const blocks = node.id === "144" ? 1 : 0;
      return {
        id: node.id,
        key: node.key,
        title: node.title,
        state: node.state,
        stateWord: node.state,
        x: head ? 0 : node.column * COLUMN_W + CARD_W / 2,
        y: head && lane !== undefined ? lane.top + lane.height / 2 : y,
        w: head ? 0 : CARD_W,
        h: head ? 0 : CARD_H,
        lane: banded ? node.lane : "all",
        column: node.column,
        sub: false,
        head,
        initials: node.id === "142" ? "BL" : "",
        avatar: node.id === "142" ? 3 : 0,
        blocks,
        pill: blocks > 0 ? `blocks ${blocks}` : null,
        pillTone: "low",
        critical: node.id === "144" || node.id === "151",
        subtasks: null,
        spoken: `${node.key} ${node.title}. ${node.state}.${blocks > 0 ? ` Blocks ${blocks} open issue.` : ""} ${n} links.`,
        pulls: node.id === "142" ? { tone: "open", label: "", tip: "1 pull request, open" } : null,
      };
    });
    const edges = EDGES.filter((edge) => ids.includes(edge.from) && ids.includes(edge.to) && (edge.look === "blocks" ? query.blocks : edge.look === "parent" ? query.parents : query.others)).map((edge): MapEdgeView => {
      const a = views[ids.indexOf(edge.from)]!;
      const b = views[ids.indexOf(edge.to)]!;
      const path = a.head || b.head ? [] : [a.x + a.w / 2, a.y, a.x + a.w / 2 + 44, a.y, b.x - b.w / 2 - 44, b.y, b.x - b.w / 2, b.y];
      return { from: ids.indexOf(edge.from), to: ids.indexOf(edge.to), look: edge.look, arrowTo: edge.look === "blocks", arrowFrom: false, words: edge.words, path, broken: false, critical: edge.from === "144" };
    });
    const columns: MapColumn[] = ["Start now", "Next", "Done"].map((label, c) => ({ left: c * COLUMN_W, right: c * COLUMN_W + CARD_W, guide: c * COLUMN_W - 44, label }));
    const centerNode = NODES.find((node) => node.id === center);
    return {
      prepared,
      revision: 1,
      project: "1",
      title: "Apps",
      scope,
      scopeText: scope === "group" && centerNode !== undefined ? `Connected to ${centerNode.key}` : "Project Apps",
      countText: `${views.length} issues, ${edges.length} links`,
      moreText: null,
      aloneText: views.length === 1 && edges.length === 0 && scope === "group" ? `${views[0]!.key} has no parent, child, blocker or other link to show.` : null,
      loopText: null,
      empty: inScope.length === 0 ? { kind: "noMatches", text: "No issues on the map match the filters." } : null,
      center: center !== null && ids.includes(center) ? center : null,
      hierarchy,
      hierarchyText: WORDS[hierarchy]!,
      banded,
      lanes,
      columns,
      nodes: views,
      edges,
      ready: ids.includes("144") ? [{ id: "144", text: "APP-144 Test with reordered rows" }] : [],
      bottlenecks: ids.includes("144") ? [{ id: "144", text: "APP-144 Test with reordered rows · blocks 1 open issue" }] : [],
      chains: ids.includes("151") ? [{ title: "APP-100 Faster sync", text: "APP-144 → APP-151", ids: ["144", "151"] }] : [],
      strip: ids.includes("144") ? ["144"] : [],
      readyNone: "Nothing is ready.",
      bottlenecksNone: "No issue blocks open work.",
      filters: {
        active: filtered,
        chips: query.filters.labels.map((id) => ({ kind: "label" as const, id, text: `Label: ${id}`, missing: false, name: `Remove the filter Label: ${id}` })),
        kinds: (["label", "epic"] as const).map((kind) => {
          const chosen = kind === "label" ? query.filters.labels.length : query.filters.epics.length;
          return { kind, title: kind === "label" ? "Label" : "Epic", chosen, chosenText: chosen === 0 ? "" : `${chosen} chosen`, name: kind === "label" ? "Label" : "Epic" };
        }),
        clearText: "Clear filters",
      },
    };
  }

  const ofPrepared = (number: number) => (current !== null && current.read.prepared === number ? current.read : null);
  const headerW = (read: MapRead) => (read.banded ? LANE_HEADER : 0);

  const map: RelationMapLike = {
    prepare(query) {
      queries.push(query);
      prepared++;
      current = { read: readOf(query, query.center ?? null) };
      return Promise.resolve(current.read);
    },
    labels(request) {
      const now = ofPrepared(request.prepared);
      const at = level(request.zoom);
      return { stale: now === null, level: at, texts: now?.nodes.map((node) => (at === "title" ? node.title : "")) ?? [], scale: request.zoom, laneHeader: now === null ? 0 : headerW(now), columnHeader: COLUMN_HEADER };
    },
    laneAt(request) {
      const now = ofPrepared(request.prepared);
      if (now === null || !now.banded || request.y < COLUMN_HEADER) return null;
      const found = now.lanes.find((lane) => {
        const top = point(request.camera, 0, lane.top, request.width, request.height).y;
        const bottom = point(request.camera, 0, lane.top + lane.height, request.width, request.height).y;
        return request.y >= top && request.y < bottom && (!lane.open || request.x < LANE_HEADER);
      });
      return found?.id ?? null;
    },
    nodeAt(request) {
      const now = ofPrepared(request.prepared);
      if (now === null || request.y < COLUMN_HEADER || request.x < headerW(now)) return null;
      const hit = now.nodes.find((node) => {
        const p = point(request.camera, node.x, node.y, request.width, request.height);
        return !node.head && Math.abs(request.x - p.x) <= (node.w * request.camera.zoom) / 2 && Math.abs(request.y - p.y) <= (node.h * request.camera.zoom) / 2;
      });
      return hit?.id ?? null;
    },
    edgeAt(request) {
      const now = ofPrepared(request.prepared);
      if (now === null) return null;
      const found = now.edges.findIndex((edge) => {
        if (edge.path.length !== 8) return false;
        const a = point(request.camera, edge.path[0]!, edge.path[1]!, request.width, request.height);
        const b = point(request.camera, edge.path[6]!, edge.path[7]!, request.width, request.height);
        const t = Math.max(0, Math.min(1, ((request.x - a.x) * (b.x - a.x) + (request.y - a.y) * (b.y - a.y)) / ((b.x - a.x) ** 2 + (b.y - a.y) ** 2 || 1)));
        return Math.hypot(request.x - (a.x + t * (b.x - a.x)), request.y - (a.y + t * (b.y - a.y))) <= 5;
      });
      return found < 0 ? null : found;
    },
    focus(request) {
      const now = ofPrepared(request.prepared);
      const node = now?.nodes.find((one) => one.id === request.selected);
      const ids = now?.nodes.map((one) => one.id) ?? [];
      const chain = node === undefined ? [] : [node.id, ...(CHAIN[node.id] ?? [])];
      return {
        stale: now === null,
        chain: chain.map((id) => ids.indexOf(id)).filter((n) => n >= 0).sort((a, b) => a - b),
        card:
          node === undefined
            ? null
            : { id: node.id, key: node.key, title: node.title, lines: [`State: ${node.state}`], links: EDGES.filter((edge) => edge.from === node.id || edge.to === node.id).map((edge) => edge.words), pulls: node.pulls ?? null, spoken: `${node.key} ${node.title}.` },
        edgeWords: request.edge === null || request.edge === undefined ? null : (now?.edges[request.edge]?.words ?? null),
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
      const mine = now.edges.map((edge, i) => (edge.from === n || edge.to === n ? i : -1)).filter((i) => i >= 0);
      if (mine.length === 0) return { stale: false, select: request.selected ?? null, edge: null, note: "No links on the map." };
      const was = mine.indexOf(request.edge ?? -1);
      const by = request.kind === "nextEdge" ? 1 : -1;
      const pick = was < 0 ? (by === 1 ? 0 : mine.length - 1) : (was + by + mine.length) % mine.length;
      return { stale: false, select: request.selected ?? null, edge: mine[pick]!, note: null };
    },
    /** Rust's fit, in short: the map at the top left of the room right of the lane headers and below the column headers. */
    fit(request) {
      const now = ofPrepared(request.prepared);
      if (now === null) return { x: 0, y: 0, zoom: 1 };
      const left = headerW(now) + 24;
      const top = COLUMN_HEADER + 24;
      const right = Math.max(...now.columns.map((c) => c.right), CARD_W);
      const bottom = Math.max(...now.lanes.map((lane) => lane.top + lane.height), ...now.nodes.map((node) => node.y + node.h / 2), 1);
      const zoom = Math.min(1, Math.max(0.1, Math.min((request.width - left - 24) / right, (request.height - top - 24) / bottom)));
      return { x: (request.width / 2 - left) / zoom, y: (request.height / 2 - top) / zoom, zoom };
    },
    zoom(request) {
      const zoom = Math.min(4, Math.max(0.1, request.camera.zoom * request.factor));
      const before = { x: (request.x - request.width / 2) / request.camera.zoom + request.camera.x, y: (request.y - request.height / 2) / request.camera.zoom + request.camera.y };
      return { x: before.x - (request.x - request.width / 2) / zoom, y: before.y - (request.y - request.height / 2) / zoom, zoom };
    },
  };

  return { map, queries };
}
