// The canvas of the relation map (stories 10.1 and 10.3): one NSH `Canvas` that `map-draw.ts` paints, and the pointer on
// it. A click on a lane header opens or folds the lane, a click on a card selects it, and a click on a curve shows its
// words (Rust's hit tests). A drag moves the map. The wheel moves the map; Control and the wheel, or a pinch, zooms about
// the pointer.

import { Canvas, token, View } from "nsh";

import { DRAG_START } from "../boards/card-drag";
import { drawMap } from "./map-draw";
import type { MapState } from "./map-state";

/** The canvas and its pointer. The sidebar's lists and the card say the same in words for screen readers. */
export function MapCanvas(props: { map: MapState }) {
  const map = props.map;
  /** The pointer now: where it went down on the canvas, the page point of the canvas's corner, whether it moved past
   * `DRAG_START`, and where it was last. */
  let gesture: { x0: number; y0: number; ox: number; oy: number; moved: boolean; lastX: number; lastY: number } | null = null;
  /** One click can come both as `onPress` and as the end of the responder: the second one at the same point is the same
   * click, so a lane does not open and fold again at once. */
  let last: { x: number; y: number; at: number } | null = null;
  const press = (x: number, y: number) => {
    const at = Date.now();
    if (last !== null && Math.hypot(last.x - x, last.y - y) <= 2 && at - last.at < 250) return;
    last = { x, y, at };
    map.pressAt(x, y);
  };
  return (
    <View
      testID="map-canvas"
      class="relative flex-1 overflow-hidden bg-background"
      accessibilityElementsHidden
      style={{ cursor: "grab" }}
      onLayout={({ bounds }) => map.setSize(bounds.size.width, bounds.size.height)}
      onPress={(e) => press(e.position.x, e.position.y)}
      onWheel={(e) => {
        const unit = e.deltaMode === "lines" ? 16 : 1;
        if (e.modifiers.control || e.modifiers.platform) map.zoomBy(Math.exp(-e.delta.y * unit * 0.01), e.position);
        else map.panBy(e.delta.x * unit, e.delta.y * unit);
      }}
      onPinch={(e) => map.zoomBy(1 + e.delta, e.position)}
      onStartShouldSetResponder={() => true}
      onResponderGrant={(e) => {
        const x0 = e.locationX;
        const y0 = e.locationY;
        gesture = { x0, y0, ox: e.pageX - x0, oy: e.pageY - y0, moved: false, lastX: x0, lastY: y0 };
        return true;
      }}
      onResponderMove={(e) => {
        const now = gesture;
        if (now === null) return;
        const x = e.pageX - now.ox;
        const y = e.pageY - now.oy;
        if (!now.moved && Math.hypot(x - now.x0, y - now.y0) <= DRAG_START) return;
        now.moved = true;
        map.panBy(now.lastX - x, now.lastY - y);
        now.lastX = x;
        now.lastY = y;
      }}
      onResponderRelease={() => {
        const done = gesture;
        gesture = null;
        // A press that did not move is a click (the same as `onPress`, which may not come once this view is the responder).
        if (done !== null && !done.moved) press(done.x0, done.y0);
      }}
      onResponderTerminate={() => {
        gesture = null;
      }}
      onResponderTerminationRequest={() => false}
    >
      <Canvas
        testID="map-drawing"
        class="flex-1"
        draw={(cx, size) => {
          const read = map.read();
          const labels = map.labels();
          if (read === null || labels === null || labels.stale) return;
          drawMap(
            cx,
            (name) => String(token(name as Parameters<typeof token>[0])),
            { read, labels, camera: map.camera(), selected: map.selectedId(), chain: map.focusInfo()?.chain ?? [], edge: map.edge(), lane: map.lane() },
            size.width,
            size.height,
          );
        }}
      />
    </View>
  );
}
