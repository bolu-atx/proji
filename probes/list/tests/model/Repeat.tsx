// Shows which keys repeat while held. The test driver cannot send the repeats themselves.
import { mount, Text } from "nsh";
import { Window } from "nsh/desktop";
import { ACTIONS } from "../../src/keybindings";
function Repeat() {
  return <Text>{`repeat: ${ACTIONS.filter((a) => a.repeat).flatMap((a) => a.keys).join(" ")}`}</Text>;
}
mount(() => <Window id="main">{Repeat}</Window>);
