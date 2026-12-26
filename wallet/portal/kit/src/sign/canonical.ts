// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The one written form of a content: what is signed can be read in exactly one way. */

/** The members of a canonical object. A number, a mark or a nested object does not exist. */
export type Content = ReadonlyMap<string, string | readonly string[]>;

/** The largest content that a page reads, in bytes of UTF-8. */
export const LARGEST = 64 * 1024;

const utf8 = new TextEncoder();

function byBytes(a: string, b: string): number {
  const [x, y] = [utf8.encode(a), utf8.encode(b)];
  const at = x.findIndex((byte, i) => byte !== y[i]);
  return at < 0 ? x.length - y.length : (x[at] ?? 0) - (y[at] ?? -1);
}

const isText = (value: unknown): value is string => typeof value === 'string' && value !== '' && !/\p{Cs}/u.test(value);

const isValue = (value: unknown): value is string | string[] =>
  isText(value) || (Array.isArray(value) && value.length > 0 && value.every(isText));

/** The canonical text of members: sorted by their bytes, without white space. */
export function write(content: Content): string {
  const names = [...content.keys()].sort(byBytes);
  return `{${names.map((name) => `${JSON.stringify(name)}:${JSON.stringify(content.get(name))}`).join(',')}}`;
}

/** Reads a canonical text. Any other form of the same content is refused with null. */
export function read(text: string, largest = LARGEST): Content | null {
  if (utf8.encode(text).length > largest) return null;
  let found: unknown;
  try {
    found = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof found !== 'object' || found === null || Array.isArray(found)) return null;
  const members = Object.entries(found);
  if (!members.every((member): member is [string, string | string[]] => isText(member[0]) && isValue(member[1]))) {
    return null;
  }
  const content = new Map(members);
  return write(content) === text ? content : null;
}
