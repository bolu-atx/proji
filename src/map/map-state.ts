// The state of the relation map (stories 10.1 and 10.3). Rust owns the graph, the scope, the filters' rules, the
// hierarchy, the lanes and their default folding, the node limit, the layout, the rank strip, the titles at each zoom,
// the hit tests, the steps and every sentence (`RelationMap`, from `Session.relationMap()`). This file keeps only what a
// person chose (the scope, the hierarchy, the switches, the filters, the lanes opened or folded, the selected issue,
// lane and edge), the camera and the canvas size, and the order of the calls.
//
// The window has ONE session (`issues.session`): this state only uses it, and keeps one `RelationMap` for it.

import { batch, cleanup, computed, effect, signal, untracked } from "nsh";
import type { ChoiceList, FilterKind, Filters, MapCamera, MapLabels, MapRead, MapStepKind, RelationMap, ViewRow } from "jira";

import { changeTarget } from "../changes/target";
import { FILTER_FIELD, hasFilters, NO_FILTERS } from "../issues/choices";
import type { DetailsRow } from "../issues/details-host";
import { createDetails } from "../issues/details-state";
import type { Issues } from "../issues/issues-state";
import { createReader } from "../issues/read-loop";
import { createShown } from "../issues/relations-state";
import { afterFrame } from "../issues/scroll-track";
import type { Context, Layer } from "../shortcuts/action";
import { DEFAULT_CHOICES, HIERARCHIES, loadMapChoices, saveMapChoices, saveMapFilters, type MapChoices } from "./map-choices";
import { toggleLaneChoice } from "./map-lanes";

/** The members of Rust's `RelationMap` that the map uses (a stand-in gives the same). */
export type RelationMapLike = Pick<RelationMap, "prepare" | "labels" | "laneAt" | "nodeAt" | "edgeAt" | "focus" | "step" | "fit" | "zoom">;

/** What the map needs from the session. */
export interface MapSession {
  /** A new relation map of this session (story 10.1). */
  relationMap(): RelationMapLike;
}

/** What the main area shows. */
export type MapMode = "loading" | "syncing" | "error" | "failed" | "empty" | "noMatches" | "map";

/** The switches that the header and the palette turn on and off. */
export type MapSwitch = "blocks" | "parents" | "others" | "closed";

/** How far an arrow key or `h`/`j`/`k`/`l` moves the map, in points. */
const PAN_STEP = 80;
/** How much `=` and `-` zoom. */
const ZOOM_STEP = 1.25;

/** Makes the state. Call it in a component: its effects end with it. `active` says whether the map is on screen: while
 * it is not, a change only marks the data as old. */
export function createMap(options: { issues: Issues; active: () => boolean }) {
  const { issues } = options;
  const session = () => issues.session();
  const choices = signal<MapChoices>(DEFAULT_CHOICES);
  const filters = signal<Filters>(NO_FILTERS);
  const loaded = signal(false);
  const read = signal<MapRead | null>(null);
  const readError = signal<string | null>(null);
  const loading = signal(true);
  const selectedId = signal<string | null>(null);
  /** The issue the map is about: the selection when the map opened, or when the scope changed. */
  const center = signal<string | null>(null);
  const project = signal<string | null>(null);
  const edge = signal<number | null>(null);
  const camera = signal<MapCamera>({ x: 0, y: 0, zoom: 1 });
  const size = signal({ width: 0, height: 0 });
  /** The lanes a person opened or folded, whatever Rust's default. Cleared when the map is about another issue. */
  const opened = signal<readonly string[]>([]);
  const folded = signal<readonly string[]>([]);
  /** The chosen lane: the selected issue's, or the last header pressed. Space opens or folds it. */
  const lane = signal<string | null>(null);
  const filterOpen = signal(false);
  const focus = { main: () => {}, details: () => {}, /** The window sets this: the action context that has the keyboard focus. */ context: (): Context => "map" };

  let dirty = false;
  let fitNext = true;
  let mapOf: { open: unknown; map: RelationMapLike } | null = null;
  /** The window's session's relation map, made once per session. */
  function relationMap(): RelationMapLike | null {
    const open = session();
    if (open === null) return null;
    if (mapOf === null || mapOf.open !== open) mapOf = { open, map: open.relationMap() };
    return mapOf.map;
  }
  const say = (text: string | null) => issues.say(text);

  // ---- reading ----------------------------------------------------------------------------------

  const query = () =>
    untracked(() => ({
      project: project(),
      center: center(),
      scope: choices().scope,
      closed: choices().closed,
      blocks: choices().blocks,
      parents: choices().parents,
      others: choices().others,
      filters: filters(),
      hierarchy: choices().hierarchy,
      opened: [...opened()],
      folded: [...folded()],
    }));

  function apply(result: MapRead) {
    batch(() => {
      read.set(result);
      readError.set(null);
      loading.set(false);
      edge.set(null);
      if (result.project !== null && result.project !== undefined) project.set(result.project);
      const now = untracked(selectedId);
      if (now === null || !result.nodes.some((node) => node.id === now)) selectedId.set(result.center ?? null);
      // The chosen lane stays while the map has it (a folded lane too), else it is the selected issue's.
      const chosen = untracked(lane);
      if (chosen === null || !result.lanes.some((one) => one.id === chosen)) lane.set(laneOf(result, untracked(selectedId)));
    });
    if (fitNext) fit();
  }

  const reader = createReader<ReturnType<typeof query>, MapRead>({
    run: (ask) => {
      const map = relationMap();
      return map === null ? Promise.reject(new Error("The saved issues are not open.")) : map.prepare(ask);
    },
    query,
    fresh: () => true,
    accept: (result) => {
      apply(result);
      return Promise.resolve();
    },
    failed: (text) => {
      batch(() => {
        readError.set(text);
        loading.set(false);
      });
    },
  });

  function request() {
    if (session() === null) return;
    reader.request();
  }

  void loadMapChoices().then((saved) => {
    batch(() => {
      choices.set(saved.choices);
      filters.set(saved.filters);
      loaded.set(true);
    });
  });

  effect(() => {
    const on = options.active();
    const ready = loaded() && session() !== null;
    if (!on || !ready) return;
    untracked(() => {
      if (read() === null || dirty) {
        dirty = false;
        request();
      }
    });
  });
  const stopChange = issues.onChange(() => {
    if (untracked(options.active)) request();
    else dirty = true;
  });
  cleanup(() => {
    reader.close();
    stopChange();
  });

  // ---- what Rust answers from memory --------------------------------------------------------------

  const zoom = computed(() => camera().zoom);
  /** The label and box width of each node at this zoom: Rust decides the level of detail. */
  let labelsFor = 0; // the prepared map of the last labels that were not stale
  const labels = computed<MapLabels | null>((previous) => {
    const now = read();
    const map = relationMap();
    if (now === null || map === null) return null;
    const next = map.labels({ prepared: now.prepared, zoom: zoom() });
    // A result that the reader dropped can make Rust's map newer than the read that shows. Its labels stay until the
    // next result comes, so the map does not go blank.
    if (next.stale && previous && !previous.stale && labelsFor === now.prepared) return previous;
    if (!next.stale) labelsFor = now.prepared;
    return next;
  });
  /** The selected node's chain of blockers and card, and the chosen edge in words. */
  const focusInfo = computed(() => {
    const now = read();
    const map = relationMap();
    return now === null || map === null ? null : map.focus({ prepared: now.prepared, selected: selectedId(), edge: edge() });
  });
  const scale = () => untracked(labels)?.scale ?? untracked(camera).zoom;
  const hit = (x: number, y: number) =>
    untracked(() => ({ prepared: read()?.prepared ?? 0, camera: camera(), width: size().width, height: size().height, x, y, selected: selectedId() }));

  function fit() {
    const now = untracked(read);
    const map = relationMap();
    const { width, height } = untracked(size);
    if (now === null || map === null || width <= 0 || height <= 0) {
      fitNext = true;
      return;
    }
    fitNext = false;
    camera.set(map.fit({ prepared: now.prepared, width, height }));
  }
  function zoomBy(factor: number, at?: { x: number; y: number }) {
    const map = relationMap();
    const { width, height } = untracked(size);
    if (map === null) return;
    camera.set(map.zoom({ camera: untracked(camera), factor, x: at?.x ?? width / 2, y: at?.y ?? height / 2, width, height }));
  }
  /** Moves the view by points on the canvas. */
  function panBy(dx: number, dy: number) {
    const by = scale();
    camera.update((now) => ({ ...now, x: now.x + dx / by, y: now.y + dy / by }));
  }

  function select(id: string | null) {
    batch(() => {
      selectedId.set(id);
      edge.set(null);
      const now = untracked(read);
      const mine = now === null ? null : laneOf(now, id);
      if (mine !== null) lane.set(mine);
    });
  }
  /** Opens or folds a lane (the chosen one by default): Rust lays out the map again. */
  function toggleLane(id: string | null = untracked(lane)) {
    const found = untracked(read)?.lanes.find((one) => one.id === id);
    if (found === undefined) return;
    const next = toggleLaneChoice(found.id, found.open, { opened: untracked(opened), folded: untracked(folded) });
    batch(() => {
      lane.set(found.id);
      opened.set(next.opened);
      folded.set(next.folded);
    });
    request();
  }
  /** Forgets the lanes a person opened or folded: Rust's defaults apply again. */
  function resetLanes() {
    batch(() => {
      opened.set([]);
      folded.set([]);
    });
  }
  function step(kind: MapStepKind) {
    const now = untracked(read);
    const map = relationMap();
    if (now === null || map === null) return;
    const result = map.step({ prepared: now.prepared, selected: untracked(selectedId), edge: untracked(edge), kind });
    if (result.stale) return request();
    batch(() => {
      selectedId.set(result.select ?? null);
      edge.set(result.edge ?? null);
    });
    if (result.note !== null && result.note !== undefined) say(result.note);
  }
  /** A click on the canvas: a lane header selects its epic and opens or folds the lane, a card selects its issue, else an
   * edge shows its words, else nothing is chosen. */
  function pressAt(x: number, y: number) {
    const map = relationMap();
    const now = untracked(read);
    if (map === null || now === null) return;
    const laneId = map.laneAt(hit(x, y));
    if (laneId !== null) {
      const head = now.lanes.find((one) => one.id === laneId)?.head ?? null;
      if (head !== null && head !== undefined) select(head);
      return toggleLane(laneId);
    }
    const id = map.nodeAt(hit(x, y));
    if (id !== null) return select(id);
    edge.set(map.edgeAt(hit(x, y)));
  }
  /** The next (1) or previous (-1) issue of the rank strip. */
  function stripStep(by: 1 | -1) {
    const list = untracked(read)?.strip ?? [];
    if (list.length === 0) return say("The rank strip is empty.");
    const at = list.indexOf(untracked(selectedId) ?? "");
    const next = at < 0 ? (by === 1 ? 0 : list.length - 1) : (at + by + list.length) % list.length;
    select(list[next]!);
  }

  // ---- choices and filters -------------------------------------------------------------------------

  function setChoices(next: MapChoices, refit = false) {
    choices.set(next);
    saveMapChoices(next);
    if (refit) fitNext = true;
    request();
  }
  function setFilters(next: Filters) {
    filters.set(next);
    saveMapFilters(next);
    request();
  }
  const filterControls = {
    toggle(kind: FilterKind, id: string) {
      const now = untracked(filters);
      const field = FILTER_FIELD[kind];
      const list = now[field];
      setFilters({ ...now, [field]: list.includes(id) ? list.filter((other) => other !== id) : [...list, id] });
    },
    remove(kind: FilterKind, id: string) {
      const now = untracked(filters);
      const field = FILTER_FIELD[kind];
      setFilters({ ...now, [field]: now[field].filter((other) => other !== id) });
    },
    clear: () => setFilters(NO_FILTERS),
    openFilter: () => filterOpen.set(true),
    setFilterOpen(open: boolean) {
      if (open === untracked(filterOpen)) return;
      filterOpen.set(open);
      if (!open) focus.main();
    },
    async choices(kind: FilterKind, text: string): Promise<ChoiceList> {
      const open = session();
      const id = untracked(project);
      if (open === null || id === null) throw new Error("The saved issues are not open.");
      return open.readChoices({ view: `project:${id}`, kind, selected: untracked(filters)[FILTER_FIELD[kind]], text });
    },
  };
  const layer = computed<Layer | null>(() => (filterOpen() ? { id: "list-menu", allow: ["list.filter.clear"] } : null));

  // ---- the details pane ----------------------------------------------------------------------------

  const shown = createShown({
    session: () => session(),
    selected: () => selectedId(),
    revision: () => read()?.revision ?? 0,
    showInList: (id) => {
      const found = untracked(read)?.nodes.some((node) => node.id === id) === true;
      if (found) select(id);
      return Promise.resolve(found);
    },
    focusDetails: () => focus.details(),
    enabled: options.active,
  });
  const details = createDetails({ session: () => session(), target: shown.id, revision: () => read()?.revision ?? 0, enabled: options.active });
  const inDetails = () => focus.context() === "details" || focus.context() === "relations";
  const targetId = (of?: "shown"): string | null => (of === "shown" || inDetails() ? shown.id() : selectedId());
  function keyOf(id: string | null): string | null {
    if (id === null) return null;
    const node = read()?.nodes.find((one) => one.id === id);
    if (node !== undefined) return node.key;
    return shown.id() === id ? (shown.relations()?.subject.openKey ?? shown.provisional()?.openKey ?? null) : null;
  }
  const targetKey = (of?: "shown") => keyOf(targetId(of));
  function refreshTarget() {
    const open = session();
    const id = untracked(targetId);
    if (open === null || id === null) return;
    if (id === untracked(shown.id)) details.refresh();
    else void open.refreshDetails(id, true).catch(() => {});
  }

  // ---- what the screen shows -------------------------------------------------------------------------

  const mode = computed<MapMode>(() => {
    const saved = issues.read();
    if (saved !== null && !saved.hasSaved) {
      if (issues.status()?.busy === true) return "syncing";
      if (issues.attention() !== null) return "error";
    }
    const now = read();
    if (now === null) return readError() !== null ? "failed" : loading() || !loaded() ? "loading" : "failed";
    const empty = now.empty;
    if (empty !== null && empty !== undefined) return empty.kind === "noMatches" ? "noMatches" : "empty";
    return "map";
  });
  const selectedNode = computed(() => {
    const id = selectedId();
    return read()?.nodes.find((node) => node.id === id) ?? null;
  });

  const controls = {
    openInJira: (of?: "shown") => issues.act.openKey(untracked(() => targetKey(of))),
    copyKey: (of?: "shown") => issues.act.copyText(untracked(() => targetKey(of))),
    copyLink: (of?: "shown") => issues.act.copyLink(untracked(() => targetKey(of))),
    openPull: (of?: "shown") => issues.act.openPull(untracked(() => targetId(of)), untracked(() => targetKey(of))),
    panLeft: () => panBy(-PAN_STEP, 0),
    panRight: () => panBy(PAN_STEP, 0),
    panUp: () => panBy(0, -PAN_STEP),
    panDown: () => panBy(0, PAN_STEP),
    zoomIn: () => zoomBy(ZOOM_STEP),
    zoomOut: () => zoomBy(1 / ZOOM_STEP),
    fit,
    next: () => step("next"),
    previous: () => step("previous"),
    nextEdge: () => step("nextEdge"),
    previousEdge: () => step("previousEdge"),
    /** `s`: the connected group of the selected issue, or the whole project. The map is about the selection from now on. */
    toggleScope() {
      const now = untracked(choices);
      center.set(untracked(selectedId) ?? untracked(center));
      resetLanes();
      setChoices({ ...now, scope: now.scope === "group" ? "project" : "group" }, true);
    },
    /** `Shift+P`: epic → story → subtask, epic → story, blocker order only, and round again. Saved in `map.view`. */
    cycleHierarchy() {
      const now = untracked(choices);
      const next = HIERARCHIES[(HIERARCHIES.indexOf(now.hierarchy) + 1) % HIERARCHIES.length]!;
      setChoices({ ...now, hierarchy: next }, true);
    },
    /** Space: opens or folds the chosen lane. */
    toggleLane: () => toggleLane(),
    toggleSwitch(which: MapSwitch) {
      const now = untracked(choices);
      setChoices({ ...now, [which]: !now[which] });
    },
    stripNext: () => stripStep(1),
    stripPrevious: () => stripStep(-1),
    openFilter: filterControls.openFilter,
    clearFilters: filterControls.clear,
    reload: request,
    /** Enter: the details pane shows the selected issue and takes the focus. */
    openDetails() {
      const id = untracked(selectedId);
      if (id === null) return;
      shown.fromSelection(id);
      shown.record();
      void afterFrame().then(() => focus.details());
    },
    /** Esc in the details: the focus goes back to the map. */
    closeDetails() {
      shown.leave();
      focus.main();
    },
    showMain: () => focus.main(),
    /** The window came to the map with this issue selected (or none): the map is about it. */
    activate(id: string | null) {
      const here = untracked(issues.view);
      batch(() => {
        if (here.startsWith("project:")) project.set(here.slice("project:".length));
        if (id !== null) {
          center.set(id);
          selectedId.set(id);
        }
        opened.set([]);
        folded.set([]);
      });
      fitNext = true;
      if (untracked(loaded) && session() !== null) request();
    },
  };

  return {
    controls,
    filter: {
      controls: filterControls,
      filterOpen: filterOpen as () => boolean,
      active: () => hasFilters(filters()),
      filters: filters as () => Filters,
      layer,
    },
    filterInfo: () => read()?.filters,
    read: read as () => MapRead | null,
    readError: readError as () => string | null,
    mode,
    choices: choices as () => MapChoices,
    camera: camera as () => MapCamera,
    size: size as () => { width: number; height: number },
    labels,
    focusInfo,
    edge: edge as () => number | null,
    lane: lane as () => string | null,
    selectedId: selectedId as () => string | null,
    selectedNode,
    details,
    shown,
    focus,
    changes: issues.changes,
    act: issues.act,
    refreshTarget,
    /** The window's panes: the map has no row to show before the details are read. */
    rowOf: (_id: string): DetailsRow | null => null,
    selectedRow: () => null as ViewRow | null,
    inRows: (id: string) => read()?.nodes.some((node) => node.id === id) === true,
    hasShownKey: () => targetKey("shown") !== null,
    hasTarget: () => targetKey() !== null,
    target: (of?: "shown") => changeTarget(targetId(of), targetKey(of), shown),
    hasIssue: () => selectedId() !== null,
    /** A lane is chosen and the map has lanes: Space can open or fold it. */
    hasLane: () => read()?.lanes.some((one) => one.id === lane()) === true,
    hasFilters: () => hasFilters(filters()),
    canRefresh: () => targetId() !== null,
    select,
    toggleLane,
    pressAt,
    panBy,
    zoomBy,
    /** The canvas has this size: the first one fits the map. */
    setSize(width: number, height: number) {
      const now = untracked(size);
      if (now.width === width && now.height === height) return;
      batch(() => {
        size.set({ width, height });
        // The camera looks at the middle of the canvas: move it by half the change, so the top left of
        // the map stays where it was (a note or the details pane must not hide the first column).
        if (!fitNext && now.width > 0 && now.height > 0) {
          const by = scale();
          camera.update((was) => ({ ...was, x: was.x + (width - now.width) / (2 * by), y: was.y + (height - now.height) / (2 * by) }));
        }
      });
      if (fitNext) fit();
    },
    /** Selects the issue if the map shows it. */
    selectIfShown(id: string): boolean {
      if (untracked(read)?.nodes.some((node) => node.id === id) !== true) return false;
      select(id);
      return true;
    },
    request,
  };
}

/** The lane of an issue on the map, or `null`. */
function laneOf(read: MapRead, id: string | null): string | null {
  if (id === null || read.lanes.length === 0) return null;
  return read.nodes.find((node) => node.id === id)?.lane ?? null;
}

/** The state of the relation map. */
export type MapState = ReturnType<typeof createMap>;
