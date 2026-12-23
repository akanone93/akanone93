// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The first value of a type, as the inspector writes it for something a person has not chosen yet: a new list entry,
 * or a field a value type cannot do without.
 */

import { enums, valueTypes } from "@plux/schema";

/** An empty value of `type`: zero, no text, no entries, the first name of an enum. */
export function emptyValue(type: string): unknown {
  const bare = type.replace(/\?$/, "");
  if (bare === "int" || bare === "double" || bare === "duration") {
    return 0;
  }
  if (bare === "bool") {
    return false;
  }
  if (bare.startsWith("list<")) {
    return [];
  }
  const names = enums.find((e) => e.name === bare)?.values;
  if (names !== undefined) {
    return names[0]?.name ?? "";
  }
  return valueTypes.some((v) => v.name === bare) ? {} : "";
}
