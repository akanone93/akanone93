// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The short description of a page: what it reads, its columns and its actions. No page has code of its own. */

export type Read = { op: string; part: string; right?: string };
export type Act = { label: string; op: string };
export type Description = { id: string; creates: string; reads: Read[]; columns: string[]; acts: Act[] };

const pairs = (text: string): [string, string][] =>
  text === ''
    ? []
    : text.split(';').map((item) => {
        const at = item.lastIndexOf(' ');
        return [item.slice(0, at), item.slice(at + 1)];
      });

/**
 * `reads` and `acts` are "words module.Operation" separated by ";". A read that needs a right of its
 * own ends with "+right".
 */
export function describe(id: string, creates: string, reads: string, columns = '', acts = ''): Description {
  return {
    id,
    creates,
    reads: pairs(reads).map(([part, last]) => {
      const [op = '', right] = last.split('+');
      return right ? { part, op, right } : { part, op };
    }),
    columns: columns === '' ? [] : columns.split(' '),
    acts: pairs(acts).map(([label, op]) => ({ label, op })),
  };
}
