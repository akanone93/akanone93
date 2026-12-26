// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

/** A share in tenths of a percent, for drawing and for words. Amounts stay whole until here. */
export function percent(value: bigint, of: bigint): number {
  return of > 0n && value > 0n ? Number((value * 1000n) / of) / 10 : 0;
}
