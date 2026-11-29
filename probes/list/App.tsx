// Normal probe entry. Benchmark entries share the same screen with an explicit startup version.
import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { ProbeApp } from "./src/ProbeApp";

mount(() => <Window id="main">{() => <ProbeApp />}</Window>);
