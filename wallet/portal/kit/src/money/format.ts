// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Money as text. An amount is whole minor units with its currency; anything else is not known. */

/** An amount as it is passed in: whole minor units and the ISO code of the currency. */
export type Money = { minor: bigint | number | string; currency: string };

const NONE = 'BIF CLP DJF GNF ISK JPY KMF KRW PYG RWF UGX UYI VND VUV XAF XOF XPF'.split(' ');
const THREE = 'BHD IQD JOD KWD LYD OMR TND'.split(' ');
const FOUR = 'CLF UYW'.split(' ');
const KNOWN = new Set(Intl.supportedValuesOf('currency'));
const GROUPS = new Intl.NumberFormat('en-GB');

/** The decimals of a currency; null for a code that is no currency. */
export function decimals(currency: string): number | null {
  if (!KNOWN.has(currency)) return null;
  if (NONE.includes(currency)) return 0;
  if (THREE.includes(currency)) return 3;
  return FOUR.includes(currency) ? 4 : 2;
}

/** The minor units as a whole number; null for a fraction, an unsafe number or any other text. */
export function units(minor: unknown): bigint | null {
  if (typeof minor === 'bigint') return minor;
  if (typeof minor === 'number') return Number.isSafeInteger(minor) ? BigInt(minor) : null;
  return typeof minor === 'string' && /^-?\d{1,30}$/.test(minor) ? BigInt(minor) : null;
}

export type Parts = { sign: '' | '−'; currency: string; whole: string; part: string };

/** The parts of an amount with all decimals of its currency; null if it is not an amount. */
export function parts(money: Money | null | undefined): Parts | null {
  const n = money ? units(money.minor) : null;
  const d = money ? decimals(money.currency) : null;
  if (!money || n === null || d === null) return null;
  const abs = n < 0n ? -n : n;
  const base = 10n ** BigInt(d);
  const part = d ? (abs % base).toString().padStart(d, '0') : '';
  return { sign: n < 0n ? '−' : '', currency: money.currency, whole: GROUPS.format(abs / base), part };
}

/** The exact text of an amount, code first; null if it is not an amount. */
export function moneyText(money: Money | null | undefined): string | null {
  const p = parts(money);
  return p && `${p.sign}${p.currency} ${p.whole}${p.part && `.${p.part}`}`;
}

const SHORT: [bigint, string][] = [
  [1_000_000_000n, 'bn'],
  [1_000_000n, 'm'],
  [1_000n, 'k'],
];

/** A shortened figure for a tile, cut and never rounded up; small amounts stay exact. */
export function shortText(money: Money): string | null {
  const n = units(money.minor);
  const d = decimals(money.currency);
  if (n === null || d === null) return null;
  const abs = n < 0n ? -n : n;
  const whole = abs / 10n ** BigInt(d);
  const step = SHORT.find(([size]) => whole >= size);
  if (!step) return moneyText(money);
  const hundredths = (whole * 100n) / step[0];
  const rest = (hundredths % 100n).toString().padStart(2, '0');
  return `${n < 0n ? '−' : ''}${money.currency} ${GROUPS.format(hundredths / 100n)}.${rest}${step[1]}`;
}

/** The share of a part in a total as a percentage from 0 to 100, for the width of a bar. */
export function share(part: bigint, total: bigint): number {
  if (total <= 0n || part <= 0n) return 0;
  return part >= total ? 100 : Number((part * 10000n) / total) / 100;
}
