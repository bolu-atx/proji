// One card of a Sprint lane. A card keeps no state: a `List` gives one component other cards as it scrolls, so every binding reads
// `props.id()` through `sprint.cardOf` (Rust's memory), and the selection is read by ID. Rust writes every word, also the accessible name.

import { Text, View } from "nsh";

import { spokenName } from "../fields/fields";
import { Markers } from "../issues/markers";
import { Icon } from "../ui/icon";
import { StatusIcon } from "../ui/status-icon";
import { TextTooltip } from "../ui/text-tooltip";
import { DRAG_START } from "./card-drag";
import { CARD_GAP, cardHeight } from "./sizes";
import type { Sprint } from "./sprint-state";

/** The title, and the note of a move that is not done yet. */
const titleOf = (card: { title: string; moveNote?: string | null }) => (card.moveNote === null || card.moveNote === undefined ? card.title : `${card.title} (${card.moveNote})`);

export function SprintCard(props: { id: () => string; sprint: Sprint }) {
  const card = () => props.sprint.cardOf(props.id());
  const selected = () => props.sprint.selectedId() === props.id();
  const shown = () => props.sprint.display.shown();
  const drag = props.sprint.drag;
  const lifted = () => drag.dragging()?.id === props.id();
  return (
    <If when={card()}>
      {(now) => (
        <View
          testID={`card:${props.id()}`}
          role="button"
          accessibilityLabel={spokenName(now().name, shown(), { due: now().fields.dueSpoken, labels: now().fields.labelsSpoken, pulls: now().pulls?.tip })}
          accessibilityState={{ selected: selected() }}
          class="mb-2 gap-1 rounded-md border border-border bg-card px-3 py-2"
          classList={{ "bg-accent border-primary": selected(), "hover:bg-accent/50": !selected(), "opacity-60": now().unavailable, "opacity-40": lifted() }}
          style={{ height: cardHeight(shown()) - CARD_GAP, cursor: now().unavailable ? undefined : "grab" }}
          onPress={() => props.sprint.select(props.id())}
          // A drag to another lane opens "Move to column…" for this card (#34). `m` does the same from the keyboard.
          onMoveShouldSetResponder={(_, gesture) => !now().unavailable && Math.hypot(gesture.dx, gesture.dy) > DRAG_START}
          onResponderGrant={(e) => {
            void drag.start(props.id(), e.pageX, e.pageY);
            return true;
          }}
          onResponderMove={(e) => drag.move(e.pageX, e.pageY)}
          onResponderRelease={(e) => drag.release(e.pageX, e.pageY)}
          onResponderTerminate={() => drag.cancel()}
          onResponderTerminationRequest={() => false}
        >
          <View class="flex-row items-center gap-2">
            <If when={now().unavailable} else={<StatusIcon kind={now().statusKind} />}>
              <Icon name="circle-question-mark" tone="muted" />
            </If>
            <Text class="flex-1 truncate text-xs tabular-nums text-muted-foreground">{now().key}</Text>
            <Text testID={`estimate:${props.id()}`} class="shrink-0 text-xs tabular-nums text-muted-foreground">{now().points ?? ""}</Text>
          </View>
          {/* The whole title in a tooltip: NSH cannot tell whether the text was cut, so every title has it. */}
          <View tooltip={<TextTooltip testID={`title-tip:${props.id()}`} text={titleOf(now())} />}>
            <Text class="truncate text-[13px] text-foreground">{titleOf(now())}</Text>
          </View>
          <Text class="truncate text-xs text-muted-foreground">{now().epic}</Text>
          <If when={shown().due && now().fields.due !== ""}>
            <Text testID={`due:${props.id()}`} class="h-4 truncate text-xs tabular-nums text-muted-foreground">{now().fields.due}</Text>
          </If>
          <If when={shown().labels && now().fields.labels !== ""}>
            <Text testID={`labels:${props.id()}`} class="h-4 truncate text-xs text-muted-foreground">{now().fields.labels}</Text>
          </If>
          <View class="flex-row items-center gap-2">
            <Text testID={`assignee:${props.id()}`} class="flex-1 truncate text-xs text-muted-foreground">{shown().assignee ? now().assignee : ""}</Text>
            <Markers row={now} pulls={shown().pulls ? now().pulls : null} />
          </View>
        </View>
      )}
    </If>
  );
}
