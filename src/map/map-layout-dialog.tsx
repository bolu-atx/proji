// The map's layout dialog (story 10.2): one row per value with its name, its range, a step down, the value and a step up,
// then "Reset to defaults" and "Done". Every word and every limit is Rust's (`MapTuning`). Tab moves through the
// buttons, Space and Return press them, Esc or a press on the backdrop closes the dialog.

import { Text, View } from "nsh";

import { ChangeDialog } from "../changes/dialog";
import { Button } from "../ui/button";
import { IconButton } from "../ui/icon-button";
import type { MapLayout } from "./map-layout-state";

/** The dialog. It shows while `layout.open()` is true. */
export function MapLayoutDialog(props: { layout: MapLayout }) {
  const { layout } = props;
  const rows = () => layout.tuning()?.rows ?? [];
  return (
    <ChangeDialog testID="map-layout" name="Map layout" title="Map layout" open={layout.open()} onCancel={layout.controls.closeLayout} width={420}>
      <View class="gap-0">
        <View class="gap-1 px-3 py-2">
          <Each of={rows()} key={(row) => row.param}>
            {(row) => (
              <View testID={`map-layout:${row().param}`} role="group" accessibilityLabel={row().label} class="flex-row items-center gap-3">
                <View class="flex-1 gap-0">
                  <Text class="text-[13px] text-popover-foreground">{row().label}</Text>
                  <Text class="text-xs text-muted-foreground">{row().range}</Text>
                </View>
                <IconButton
                  testID={`map-layout:${row().param}:down`}
                  icon="chevron-left"
                  label={`${row().label}: step down`}
                  disabled={row().atMin}
                  onPress={() => layout.controls.step(row().param, -1)}
                />
                <Text testID={`map-layout:${row().param}:value`} class="w-12 text-center text-[13px] tabular-nums text-popover-foreground">
                  {row().value}
                </Text>
                <IconButton
                  testID={`map-layout:${row().param}:up`}
                  icon="chevron-right"
                  label={`${row().label}: step up`}
                  disabled={row().atMax}
                  onPress={() => layout.controls.step(row().param, 1)}
                />
              </View>
            )}
          </Each>
        </View>
        <View class="flex-row items-center justify-end gap-2 border-t border-border px-3 py-2">
          <Button testID="map-layout-reset" label="Reset to defaults" variant="ghost" disabled={layout.tuning()?.defaults !== false} onPress={layout.controls.reset} />
          <Button testID="map-layout-done" label="Done" onPress={layout.controls.closeLayout} />
        </View>
      </View>
    </ChangeDialog>
  );
}
