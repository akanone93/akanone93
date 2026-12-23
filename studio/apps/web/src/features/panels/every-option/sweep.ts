// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * One shard of the sweep over every option of every property (STU-062): each distinct editor is mounted and pressed,
 * then what it wrote is given to every property that uses it. Editors are spread over the shards by their cost, so no
 * file runs long.
 */

import { expect, test } from "bun:test";
import { distinct, refusals, summary } from "./check.ts";
import { type Editor, editors } from "./editors.ts";
import { mount } from "./harness.tsx";
import { KNOWN } from "./known.ts";
import { operate } from "./operate.ts";

export const SHARDS = 4;

/** Seconds an editor costs where it is far above the rest, measured on a busy machine. */
const COST: Readonly<Record<string, number>> = {
  InputDecoration: 22,
  "list<DropdownMenuEntry>": 20,
  ButtonStyle: 15,
  TextStyle: 8,
  BoxDecoration: 8,
  WidgetStateColor: 4,
  ShapeBorder: 3,
};

/** The editors of shard `at`: the costliest first, each to the shard that is lightest so far. */
export function shardOf(at: number): Editor[] {
  const load = Array.from({ length: SHARDS }, () => 0);
  const own: Editor[] = [];
  const cost = (e: Editor) => COST[e.key] ?? 0.2 + e.uses.length / 100;
  for (const e of [...editors()].sort((a, b) => cost(b) - cost(a) || a.key.localeCompare(b.key, "en"))) {
    const to = load.indexOf(Math.min(...load));
    load[to] = (load[to] ?? 0) + cost(e);
    if (to === at) {
      own.push(e);
    }
  }
  return own;
}

export function sweep(at: number): void {
  test(`[STU-062] [WGT-002] every option writes what the validator accepts, shard ${at + 1} of ${SHARDS}`, async () => {
    const written: [Editor, unknown[]][] = [];
    for (const e of shardOf(at)) {
      const ed = await mount(e.type, "v", undefined, e.type.includes("ImageSource"), e.constraints);
      await operate(ed, e.type, "v", e.constraints).catch((error: Error) => {
        error.message = `${e.key}: ${error.message}`;
        throw error;
      });
      const values = distinct(ed.log);
      expect([e.key, values.length > 0]).toEqual([e.key, true]);
      written.push([e, values]);
    }
    const found = await refusals(written);
    expect(summary(found.filter((r) => !KNOWN.some((k) => k.matches(r))))).toEqual([]);
  }, 600_000);
}
