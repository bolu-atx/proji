import { Text, View } from "nsh";

/** What an area shows when it has nothing: one short sentence in the middle. Add an action only
 * when there is a useful one. */
export function EmptyState(props: { message: string }) {
  return (
    <View testID="empty-state" class="flex-1 items-center justify-center p-4">
      <Text class="text-[13px] leading-5 text-muted-foreground">{props.message}</Text>
    </View>
  );
}
