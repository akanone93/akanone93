// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The params of an OpenScreen command from the Parameters field (DEV-011, build log row 373): a JSON object whose
 * values the device reads as text, as it reads a deep link's, and types by the page's declared params. A string stays
 * as it is; any other value is sent as its JSON text (`3`, `true`, `{"a":1}`). An empty field sends none. Null when the
 * field is not a JSON object, so nothing is sent.
 */
export function screenParams(text: string): Record<string, string> | null {
  const trimmed = text.trim();
  if (trimmed === "") {
    return {};
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(trimmed);
  } catch {
    return null;
  }
  if (parsed === null || typeof parsed !== "object" || Array.isArray(parsed)) {
    return null;
  }
  return Object.fromEntries(
    Object.entries(parsed).map(([key, value]) => [key, typeof value === "string" ? value : JSON.stringify(value)]),
  );
}
