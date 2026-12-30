// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Words for names of the interface: a code becomes a readable label. */
export function wordsOf(name: string): string {
  const text = name
    .replace(/^.*_(SECTION|REASON|KIND|STATE)_/, '')
    .replace(/([a-z])([A-Z])/g, '$1 $2')
    .replaceAll('_', ' ')
    .toLowerCase();
  return text.charAt(0).toUpperCase() + text.slice(1);
}
