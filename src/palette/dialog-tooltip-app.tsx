// The smallest proof for `dialog-tooltip.test.tsx`: two buttons with tooltips and one NSH `Dialog` that Cmd+K opens
// and closes. Test only: no app file imports it.

import { keymap, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Button, Dialog } from "nsh/base";

const open = signal(false);

function App() {
  keymap.bind("mod+k", () => open.update((value) => !value));
  return (
    <View class="flex-1 p-4">
      <Button testID="b1" onPress={() => {}} tooltip={<Text testID="b1:tip">one</Text>}>
        <Text>one</Text>
      </Button>
      <Button testID="b2" onPress={() => {}} tooltip={<Text testID="b2:tip">two</Text>}>
        <Text>two</Text>
      </Button>
      <Dialog testID="dlg" open={open()} animation="none" onCancel={() => open.set(false)} onOpenChange={(event) => event.open || open.set(false)}>
        <Button testID="inner" onPress={() => open.set(false)}>
          <Text>inner</Text>
        </Button>
      </Dialog>
    </View>
  );
}

mount(() => (
  <Window id="main" title="proof">
    {() => <App />}
  </Window>
));
