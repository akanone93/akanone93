// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * Compares the cards of the business portal with the modules (PRT-501): the mark of an operation with the
 * approval that its module asks for, and every operation of a company, merchant or partner with the pages.
 */
import type { Card } from '../src/engine/model.ts';

export type Approval = 'NONE' | 'BY_CONTENT' | 'REQUIRED';

/** The approval of each operation, from the text of an interface description. */
export function approvalsOf(text: string): Map<string, Approval> {
  const module = text.match(/^service (\w+)Service \{/m)?.[1]?.toLowerCase();
  const found = new Map<string, Approval>();
  if (!module) return found;
  for (const block of text.split(/^ {2}rpc /m).slice(1)) {
    const approval = block.match(/^\s*approval: APPROVAL_REQUIREMENT_(\w+)$/m)?.[1];
    if (approval) found.set(`${module}.${block.match(/^\w+/)?.[0]}`, approval as Approval);
  }
  return found;
}

/** The operations of one cell: `module.First`, `Second` belong to the same module. */
export function operationsIn(cell: string): string[] {
  let module = '';
  return [...cell.matchAll(/`([^`]+)`/g)].map(([, name = '']) => {
    if (name.includes('.')) module = name.split('.')[0] ?? '';
    return name.includes('.') ? name : `${module}.${name}`;
  });
}

/** The operations that a company, merchant or partner may call, from the tables of a module document. */
export function outsideCalls(text: string): string[] {
  return text.split('\n').flatMap((line) => {
    const [, names = '', callers = '', ...rest] = line.split('|');
    if (rest.length < 3 || !/^ `[a-z]+\.[A-Z]/.test(names)) return [];
    // What stands in brackets behind `system` are parts, not callers of their own.
    const own = callers.replace(/`system`\s*\([^)]*\)/g, '');
    return /`(merchant|business|partner)`/.test(own) ? operationsIn(names) : [];
  });
}

/** `without` are the operations that the table "Operations without a page" names. */
export function markFaults(
  cards: readonly Card[],
  approvals: ReadonlyMap<string, Approval>,
  outside: readonly string[],
  without: readonly string[],
): string[] {
  const faults: string[] = [];
  const paged = new Set<string>();
  for (const card of cards) {
    for (const { op, cls } of card.calls) {
      paged.add(op);
      const marked = cls?.startsWith('phone') ?? false;
      const approval = approvals.get(op);
      if (approval === 'REQUIRED' && !marked)
        faults.push(`${card.id}: ${op} needs an approval; the card names no phone`);
      if (approval === 'NONE' && marked) faults.push(`${card.id}: ${op} needs no approval; the card names a phone`);
    }
  }
  const known = new Set([...paged, ...without]);
  for (const op of new Set(outside)) {
    if (approvals.has(op) && !known.has(op)) faults.push(`${op}: stands on no card and not among those without a page`);
  }
  return faults;
}
