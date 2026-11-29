// The timeline probe's entry: one window, one screen. It is a technical test app and never ships.
import { mount } from "nsh";
import { Window } from "nsh/desktop";

import { TimelineProbe } from "./src/TimelineProbe";

mount(() => <Window id="main">{() => <TimelineProbe />}</Window>);
