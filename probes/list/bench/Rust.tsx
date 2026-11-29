// A real probe entry, also supported by --target macos. No headless module mocks.
import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { ProbeApp } from "../src/ProbeApp";

mount(() => <Window id="main">{() => <ProbeApp initialVersion="rust-list" />}</Window>);
