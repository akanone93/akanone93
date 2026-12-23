// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { Known, Refusal } from "./check.ts";

const says = (part: string) => (r: Refusal) => r.errors.every((e) => e.includes(part));

/** What the sweep has found and is not yet fixed; each fix takes its entry out. */
export const KNOWN: readonly Known[] = [
  {
    finding: "E-A-p2-01 a dimension token on a count or duration",
    matches: says("is a dimension token, which cannot be"),
  },
  { finding: "E-A-p2-02 a dimension token unbinds outside the range", matches: says("is outside [") },
  { finding: "E-A-p2-03 a negative duration", matches: says("is not a duration") },
  { finding: "E-A-p2-04 a value type without its required fields", matches: says(" needs field ") },
  { finding: "E-A-p2-04 money without its currency", matches: says('want {"amount", "currency"}') },
  { finding: "E-A-p2-05 a cleared gradient stop", matches: says("null is not a color") },
  { finding: "E-A-p2-06 a new list entry of an enum", matches: says("is not a value of") },
  { finding: "E-A-p2-06 a new entry of a list of lists", matches: says("expected a list (") },
  { finding: "E-A-p2-07 a map edited as text", matches: says("expected an object (map<") },
  { finding: "E-A-p2-08 a fixed set of words edited as text", matches: says("does not match ^(") },
];
