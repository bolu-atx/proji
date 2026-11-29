// The numbers of a measurement run: median, slowest and the like. Pure functions.

/** The result of one scenario: every sample, and the summary of them. */
export interface Summary {
  /** Every measured sample, in milliseconds, in the order taken. Warm-up samples are not here. */
  samples: number[];
  n: number;
  medianMs: number;
  slowestMs: number;
  fastestMs: number;
}

/** The middle sample, or the mean of the two middle ones. */
export function median(values: readonly number[]): number {
  if (values.length === 0) return NaN;
  const sorted = values.slice().sort((a, b) => a - b);
  const mid = sorted.length >> 1;
  return sorted.length % 2 === 1 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

/** Rounds to 3 decimals, so the JSON stays short. */
export function round(value: number): number {
  return Math.round(value * 1000) / 1000;
}

/** The summary of `samples`. */
export function summarize(samples: readonly number[]): Summary {
  const rounded = samples.map(round);
  return {
    samples: rounded,
    n: rounded.length,
    medianMs: round(median(rounded)),
    slowestMs: rounded.length === 0 ? NaN : Math.max(...rounded),
    fastestMs: rounded.length === 0 ? NaN : Math.min(...rounded),
  };
}

/** What a run can say about a target. A time that does not reach the pixels can prove that a target
 * is missed, never that it is met. */
export type Verdict = "over target" | "not proven";

/** `over target` when the slowest of `lowerBounds` is at or over `target`. Each value must be a time
 * that is never longer than the real time (the handler's own work, see `frames.ts`). Under the
 * target it proves nothing, so the verdict is `not proven`: there is no pass. */
export function verdict(lowerBounds: readonly number[], target: number): Verdict {
  return lowerBounds.some((v) => v >= target) ? "over target" : "not proven";
}

/** The overall verdict: `over target` if any one is, else `not proven`. */
export function overall(verdicts: readonly Verdict[]): Verdict {
  return verdicts.includes("over target") ? "over target" : "not proven";
}
