import { mount, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Core } from "jira";

function App() {
  return (
    <View testID="root" class="flex-1 items-center justify-center bg-background">
      <Text testID="core-version" class="text-foreground">{`Core ${Core.version()}`}</Text>
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
