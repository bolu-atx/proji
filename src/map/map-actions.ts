// The actions of the relation map for the one action list (story 10.1, docs/shortcuts.md). No NSH calls: the state gives
// the functions, so a test can check the list with stand-ins. Enter (details), `f` (filter), `o`, `y` and their shifted keys
// are the list's actions, and they also work in the `map` context (`issues/issue-actions.ts`). The change screens' letters
// (`s`, `a`, `l`, `c`, `p`) do not: `s` and `l` belong to the map, and the changes still open from the details pane.

import type { Action } from "../shortcuts/action";
import type { MapSwitch } from "./map-state";

/** What the actions do. `map-state.ts` makes the real ones. */
export interface MapControls {
  panLeft(): void;
  panRight(): void;
  panUp(): void;
  panDown(): void;
  zoomIn(): void;
  zoomOut(): void;
  fit(): void;
  next(): void;
  previous(): void;
  nextEdge(): void;
  previousEdge(): void;
  toggleScope(): void;
  toggleSwitch(which: MapSwitch): void;
  unpin(): void;
  /** Opens the layout dialog (story 10.2). */
  openLayout(): void;
  stripNext(): void;
  stripPrevious(): void;
  hasIssue(): boolean;
  canPin(): boolean;
  /** Goes to the Map view (`Cmd+5`, `g m`). It uses saved data: it never waits for the network or starts a sync. */
  showMap(): void;
}

/** The map's actions. Panning repeats, and every key beats a focused control. */
export function mapActions(map: MapControls): Action[] {
  const plain = (id: string, label: string, keys: string[], run: () => void, more: Partial<Action> = {}): Action => ({
    id,
    label,
    group: "Map",
    keys,
    contexts: ["map"],
    overFocused: true,
    run,
    ...more,
  });
  const pan = (id: string, label: string, keys: string[], run: () => void) => plain(id, label, keys, run, { repeat: true });
  const selected = { enabled: () => map.hasIssue() };
  return [
    { id: "view.map", label: "Go to the relation map", group: "View", keys: ["mod+5", "g m"], contexts: ["global"], run: () => map.showMap() },
    plain("map.next", "Go to the next issue on the map", ["."], () => map.next()),
    plain("map.previous", "Go to the previous issue on the map", [","], () => map.previous()),
    plain("map.edge.next", "Go to the next link of the issue", ["]"], () => map.nextEdge(), selected),
    plain("map.edge.previous", "Go to the previous link of the issue", ["["], () => map.previousEdge(), selected),
    plain("map.scope", "Switch between the connected group and the project", ["s"], () => map.toggleScope()),
    pan("map.pan.left", "Move the map left", ["left", "h"], () => map.panLeft()),
    pan("map.pan.right", "Move the map right", ["right", "l"], () => map.panRight()),
    pan("map.pan.up", "Move the map up", ["up", "k"], () => map.panUp()),
    pan("map.pan.down", "Move the map down", ["down", "j"], () => map.panDown()),
    plain("map.zoom.in", "Zoom in", ["plus"], () => map.zoomIn()),
    plain("map.zoom.out", "Zoom out", ["minus"], () => map.zoomOut()),
    plain("map.fit", "Fit the map in the window", ["0"], () => map.fit()),
    plain("map.unpin", "Unpin the issue", ["x"], () => map.unpin(), { enabled: () => map.canPin() }),
    plain("map.layout", "Tune the map's layout", ["shift+p"], () => map.openLayout()),
    plain("map.strip.next", "Go to the next issue of the rank strip", ["n"], () => map.stripNext()),
    plain("map.strip.previous", "Go to the previous issue of the rank strip", ["shift+n"], () => map.stripPrevious()),
    plain("map.blocks", "Show or hide blocker links", [], () => map.toggleSwitch("blocks")),
    plain("map.parents", "Show or hide parent links", [], () => map.toggleSwitch("parents")),
    plain("map.others", "Show or hide other links", [], () => map.toggleSwitch("others")),
    plain("map.closed", "Show or hide closed issues", [], () => map.toggleSwitch("closed")),
  ];
}
