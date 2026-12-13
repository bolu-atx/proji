// The pull request marker (story 6.11) of an Issues row, a Planning row, a Sprint card and the map's card. Rust decides
// the color, the count (only above 1) and the words of the tooltip and the accessible name. The glyph is our own drawing,
// colored with theme tokens. The text is said too, so color is never the only sign.

import { Text, View } from "nsh";

import type { PullMark, PullTone } from "jira";

import { Icon, type IconTone } from "../ui/icon";
import { TextTooltip } from "../ui/text-tooltip";

const TONE: Record<PullTone, IconTone> = { open: "success", merged: "primary-text", declined: "destructive", other: "muted" };

/** The marker of one issue, or nothing. In a row it sits in the markers' slot (`markers.tsx`). */
export function PullMarker(props: { id: string; mark: PullMark | null | undefined }) {
  return (
    <View class="shrink-0 flex-row items-center">
      <If when={props.mark}>
        {(mark) => (
          <View
            testID={`pulls:${props.id}`}
            role="group"
            accessibilityLabel={mark().tip}
            tooltip={<TextTooltip text={mark().tip} testID={`pulls:${props.id}:tip`} />}
            class="h-5 shrink-0 flex-row items-center gap-1"
          >
            <Icon name="pull-request" tone={TONE[mark().tone]} small />
            <If when={mark().label !== ""}>
              <Text class="text-xs tabular-nums text-muted-foreground">{mark().label}</Text>
            </If>
          </View>
        )}
      </If>
    </View>
  );
}
