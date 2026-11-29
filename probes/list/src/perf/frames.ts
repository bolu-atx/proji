// Waiting for frames, and what a frame callback proves. Everything below was read in the NSH 0.7.2
// source (crates in ~/.cargo/registry/src/*/):
//
// - JS asks for a frame with `requestAnimationFrame`. At the end of the engine's turn the engine
//   first submits the turn's batch of changes to the platform (nsh-engine lib.rs:3064, `submit_mount`
//   is lib.rs:4085), then asks for a frame (lib.rs:3084, `request_frame` is lib.rs:3793). Both go
//   through one channel, so the batch arrives before the frame request.
// - On macOS the main thread takes the batch at once when nothing animates, and puts it in a queue
//   while native animations run (nsh-platform-macos surface.rs:781-812 `drain`, `defers_batches`).
//   The frame request only sets a flag (surface.rs:854, `Message::Frame`).
// - At the next display tick the platform first applies queued batches, for 4 ms at most but at
//   least one (surface.rs:1399 `tick`, 1446-1466 `apply_queued`, 101 `FRAME_BATCHES`), and only then
//   sends the frame message to the engine (surface.rs:1426-1428). The engine thread runs the
//   callbacks when it handles that message (nsh-engine lib.rs:4501-4507, nsh-js host.rs:1146
//   `run_frame`). It does so in parallel with the main thread, which goes on with the tick.
//
// So, the FIRST callback after a change:
//   - runs after the platform applied at least one queued batch, but not necessarily the batch of
//     the change: when batches are queued ahead of it and 4 ms ran out, it waits for a later tick;
//   - can run AFTER the pixels of the change, when the batch was applied on arrival (an idle
//     surface) and the screen was drawn before the tick;
//   - does not say that anything was drawn: the callback runs on the engine thread while the
//     main thread draws or has not drawn yet.
// The SECOND callback was asked for in the first one, so it runs at least one tick later, and only
// then are more queued batches applied (again for 4 ms at most). It is not proof that every batch of
// the change was applied either, and not proof of pixels.
// Rows that a scroll brings into view are bound later still: the platform reports the new viewport
// and the engine binds the rows "a frame after the report at best" (nsh-core core/list.rs:88-93).
// Neither callback is "the visible change".

import { revealsSettled } from "../reveal";

/** Resolves with `performance.now()` inside the next frame callback. */
export function nextFrame(): Promise<number> {
  return new Promise((resolve) => requestAnimationFrame(() => resolve(performance.now())));
}

/** Resolves after `ms` milliseconds. */
export function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

/** Lets the app finish the work that a change started: a few frames and a short pause. */
export async function settle(): Promise<void> {
  await nextFrame();
  await sleep(150);
  await nextFrame();
  await revealsSettled();
}

/** The times of one sample, in milliseconds, all counted from just before `act` runs. */
export interface Times {
  /** From the start to the end of `act`'s own synchronous work (the handler and the bindings it ran
   * at once). It is never longer than the real time from the key press to the pixels, because the
   * key press comes before it starts and the pixels come after it ends. It is the only number here
   * that can show a failure. */
  handler: number;
  /** To the first frame callback after `act`. Not a bound in either direction: see above. */
  firstCallback: number;
  /** To the second frame callback after `act`. Same. */
  secondCallback: number;
  /** To the second frame callback after both `act` and the scroll it asked for have settled. It
   * waits for extra frames, so it can be longer than the real time. Information only. */
  afterReveal: number;
}

/** Runs `act` and takes the four times. */
export async function timeAction(act: () => void): Promise<Times> {
  const start = performance.now();
  act();
  const handler = performance.now() - start;
  return finishTimes(start, handler);
}

/** Takes the callback times of a sample whose action has run. `start` and `handler` are measured
 * by the caller, right around the action. */
export async function finishTimes(start: number, handler: number): Promise<Times> {
  const first = await nextFrame();
  const second = await nextFrame();
  await revealsSettled();
  await nextFrame();
  const settled = await nextFrame();
  return { handler, firstCallback: first - start, secondCallback: second - start, afterReveal: settled - start };
}
