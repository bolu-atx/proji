// A stand-in for the layout members of Rust's `RelationMap` (story 10.2), for the headless tests. It keeps seven made-up
// values with Rust's steps and ranges, so a test can press the dialog's buttons and see the saved text. The real rules
// (ranges, defaults, the check of saved text and the new layout) are Rust's and are tested in ext/jira/src/map/tuning_tests.rs
// and ext/jira/tests/map_view.rs.

import type { MapParam, MapTuning, TuneRequest } from "jira";

/** Rust's order, names, steps, ranges and defaults. A step of 0 is the growth direction, which goes round. */
const PARAMS: readonly { param: MapParam; label: string; step: number; min: number; max: number; value: number }[] = [
  { param: "repulsion", label: "Repulsion", step: 10, min: 0, max: 300, value: 60 },
  { param: "springLength", label: "Spring length", step: 1, min: 1, max: 30, value: 6 },
  { param: "springStrength", label: "Spring strength", step: 0.01, min: 0, max: 0.5, value: 0.08 },
  { param: "gravity", label: "Gravity", step: 0.01, min: 0, max: 0.2, value: 0.03 },
  { param: "growth", label: "Growth direction", step: 0, min: 0, max: 4, value: 3 },
  { param: "growthStrength", label: "Growth strength", step: 0.05, min: 0, max: 2, value: 0.3 },
  { param: "damping", label: "Damping", step: 0.05, min: 0.1, max: 0.95, value: 0.6 },
];
const GROWTH = ["Off", "Left", "Up", "Right", "Down"];

/** The stand-in, and the saved texts it was given. */
export function createTuningStandIn() {
  const values = new Map(PARAMS.map((one) => [one.param, one.value]));
  const loaded: (string | null)[] = [];

  function tuning(): MapTuning {
    const rows = PARAMS.map((one) => {
      const value = values.get(one.param)!;
      const shown = one.step === 0 ? GROWTH[value]! : value.toFixed(one.step < 1 ? 2 : 0);
      const range = one.step === 0 ? "Off, Left, Up, Right or Down" : `${one.min.toFixed(one.step < 1 ? 2 : 0)} to ${one.max.toFixed(one.step < 1 ? 2 : 0)}`;
      return { param: one.param, label: one.label, value: shown, range, atMin: one.step !== 0 && value <= one.min, atMax: one.step !== 0 && value >= one.max };
    });
    return { rows, saved: JSON.stringify(Object.fromEntries(values)), defaults: PARAMS.every((one) => values.get(one.param) === one.value) };
  }

  return {
    loaded,
    layoutSettings: tuning,
    loadLayout(saved?: string | null) {
      loaded.push(saved ?? null);
      const data: unknown = saved === null || saved === undefined ? {} : JSON.parse(saved);
      for (const one of PARAMS) {
        const value = (data as Record<string, unknown>)[one.param];
        values.set(one.param, typeof value === "number" ? Math.min(one.max, Math.max(one.min, value)) : one.value);
      }
      return tuning();
    },
    tune(request: TuneRequest) {
      if (request.param === null || request.param === undefined) {
        for (const one of PARAMS) values.set(one.param, one.value);
      } else {
        const one = PARAMS.find((p) => p.param === request.param)!;
        const now = values.get(one.param)!;
        const next = one.step === 0 ? (now + request.steps + 5) % 5 : Math.min(one.max, Math.max(one.min, Math.round((now + request.steps * one.step) * 1e6) / 1e6));
        values.set(one.param, next);
      }
      return tuning();
    },
  };
}
