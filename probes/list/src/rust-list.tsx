// Commands and a read-only toolbar mirror. Rust owns every value in the snapshot.
import { cleanup, signal } from "nsh";
import { Fixture, RustList, type RustListRef, type Snapshot } from "list-native";
import { setOffsetScroller } from "./reveal";

export const rustSnapshot = signal<Snapshot | null>(null);
let ref: RustListRef | undefined;
export function rustCommand(command: string, argument = "") { ref?.command(command, argument); }
export function RustRows() {
  cleanup(() => { ref = undefined; rustSnapshot.set(null); });
  cleanup(setOffsetScroller((offset) => ref?.scroll(offset)));
  return <RustList dataset={Fixture.dataset()} class="flex-1" ref={ref} onChange={({ value }) => rustSnapshot.set(value)} />;
}
