// A small measurement hook, copied from probes/list/src/perf/frames.ts. Nothing in the probe calls
// it: run it by hand, in a scratch copy, when a frame time is wanted. It is not a test and it is
// not in the gate. A frame callback is not proof that the screen drew: see that file's comment for
// what NSH 0.7.2 does and does not promise about it.

/** Resolves with `performance.now()` inside the next frame callback. */
export function nextFrame(): Promise<number> {
  return new Promise((resolve) => requestAnimationFrame(() => resolve(performance.now())));
}

/** The times of one sample, in milliseconds, counted from just before `act` runs. */
export interface Times {
  /** The synchronous work of the handler. It can show a failure, but it is not the time to the
   * screen. */
  handler: number;
  /** To the first frame callback after `act`. Not a bound in either direction. */
  firstCallback: number;
  /** To the second frame callback after `act`. Same. */
  secondCallback: number;
}

/** Runs `act` and takes the times. */
export async function timeAction(act: () => void): Promise<Times> {
  const start = performance.now();
  act();
  const handler = performance.now() - start;
  const first = await nextFrame();
  const second = await nextFrame();
  return {
    handler,
    firstCallback: first - start,
    secondCallback: second - start,
  };
}
