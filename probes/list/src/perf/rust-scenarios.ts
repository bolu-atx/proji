// Rust commands are queued. These handler samples omit command execution; the trace tool
// reports commits separately. Neither is a fair total or proof of pixels.
import { setTreeImpl } from "../actions";
import { rustCommand, rustSnapshot } from "../rust-list";
import { scrollToOffset } from "../reveal";
import { settle, timeAction } from "./frames";
import { WARMUP, type Series } from "./scenarios";

export async function rustMeasured(command: string, runs: number, argument = ""): Promise<Series> {
  setTreeImpl("rust-list");
  await settle();
  rustCommand("reload");
  await settle();
  const series: Series = { handler: [], firstCallback: [], secondCallback: [], afterReveal: [] };
  for (let i = 0; i < WARMUP + runs; i++) {
    if (command === "open") { rustCommand("close", "10000"); await settle(); }
    if (command === "close") { rustCommand("open", "10000"); await settle(); }
    const before = rustSnapshot();
    const arg = command === "move" ? (i % 2 === 0 ? "1" : "-1") : argument;
    const times = await timeAction(() => { if (command === "scroll") scrollToOffset(i % 2 === 0 ? 360 : 0); else rustCommand(command, arg); });
    await settle();
    const after = rustSnapshot();
    if (!after || after.issueCount !== 5000) throw new Error(`Rust ${command}: missing fixture`);
    if (command === "move" && before?.selectedId === after.selectedId) throw new Error("Rust move did not move");
    if (command === "close" && after.rowCount >= 4500) throw new Error("Rust close did not hide largest parent");
    if (command === "open" && after.rowCount !== 5000) throw new Error("Rust open did not restore rows");
    if (command === "layout" && before?.layout === after.layout) throw new Error("Rust layout did not switch");
    if (i >= WARMUP) for (const key of Object.keys(series) as (keyof Series)[]) series[key].push(times[key]);
  }
  return series;
}
