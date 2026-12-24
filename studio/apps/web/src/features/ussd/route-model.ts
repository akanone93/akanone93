// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/** The entry at `from` moved to `to`; a target outside the list leaves it as it is. */
export function moved<T>(list: readonly T[], from: number, to: number): T[] {
  const out = [...list];
  if (from < 0 || from >= out.length || to < 0 || to >= out.length || from === to) {
    return out;
  }
  out.splice(to, 0, ...out.splice(from, 1));
  return out;
}

/** The menu entry, counted from 1, that the server's refusal names, or 0. */
export function blockedEntry(reason: string): number {
  return Number(/menu entry (\d+)/.exec(reason)?.[1] ?? 0);
}

/** A text per language with blank texts left out, as the server wants them. */
export function filled(texts: Readonly<Record<string, string>>): Record<string, string> {
  return Object.fromEntries(Object.entries(texts).filter(([, text]) => text.trim() !== ""));
}
