import { mount } from "nsh";
import { Window } from "nsh/desktop";

import { KeyedTree } from "./tree-fixture";

mount(() => <Window id="main">{() => <KeyedTree guarded={false} />}</Window>);
