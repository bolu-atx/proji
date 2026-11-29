// The read loop: one read at a time, one more if something changed, old answers dropped.
// NONE OF THESE TESTS HAS BEEN RUN.
import { expect, test } from "nsh/test";

import { createReader } from "./read-loop";

function gate<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((ok, bad) => {
    resolve = ok;
    reject = bad;
  });
  return { promise, resolve, reject };
}
const tick = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

test("many requests while one read runs make one more read, and the first answer is dropped", async () => {
  const gates = [gate<number>(), gate<number>()];
  const asked: number[] = [];
  const shown: number[] = [];
  let query = 1;
  const reader = createReader<number, number>({
    run: (q) => {
      asked.push(q);
      return gates[asked.length - 1]!.promise;
    },
    query: () => query,
    fresh: () => true,
    accept: async (result) => {
      shown.push(result);
    },
    failed: () => {},
  });
  reader.request();
  reader.request();
  reader.request();
  await tick();
  expect(asked).toEqual([1]); // one at a time
  query = 2;
  reader.request();
  gates[0]!.resolve(10); // the answer to the old question
  await tick();
  expect(shown).toEqual([]); // dropped
  expect(asked).toEqual([1, 2]); // one more read, with the new choices
  gates[1]!.resolve(20);
  await tick();
  expect(shown).toEqual([20]);
});

test("an answer for an older revision is not shown, and a failure is reported once", async () => {
  const shown: number[] = [];
  const failures: string[] = [];
  let next: Promise<number> = Promise.resolve(5);
  const reader = createReader<null, number>({
    run: () => next,
    query: () => null,
    fresh: (result) => result >= 5,
    accept: async (result) => {
      shown.push(result);
    },
    failed: (message) => failures.push(message),
  });
  reader.request();
  await tick();
  next = Promise.resolve(3); // older
  reader.request();
  await tick();
  expect(shown).toEqual([5]);
  next = Promise.reject(new Error("Rust says no"));
  reader.request();
  await tick();
  expect(failures).toEqual(["Rust says no"]);
  next = Promise.resolve(6);
  reader.request();
  await tick();
  expect(shown).toEqual([5, 6]); // it recovers
});

test("a closed reader shows nothing", async () => {
  const shown: number[] = [];
  const g = gate<number>();
  const reader = createReader<null, number>({ run: () => g.promise, query: () => null, fresh: () => true, accept: async (r) => { shown.push(r); }, failed: () => {} });
  reader.request();
  await tick();
  reader.close();
  g.resolve(1);
  await tick();
  expect(shown).toEqual([]);
  reader.request();
  await tick();
  expect(shown).toEqual([]);
});
