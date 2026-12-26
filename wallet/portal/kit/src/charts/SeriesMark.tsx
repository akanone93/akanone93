// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { SERIES } from '../ui/primitives';

/** The sign of a series: diamond, circle, triangle, square, in the standard's colour order. */
export function SeriesMark({ n, size = 9 }: { n: number; size?: number }) {
  const c = SERIES[n % 4];
  return (
    <svg viewBox="0 0 10 10" width={size} height={size} aria-hidden className="shrink-0">
      {n % 4 === 0 && <path d="M5 0 10 5 5 10 0 5Z" fill={c} />}
      {n % 4 === 1 && <circle cx="5" cy="5" r="4.4" fill={c} />}
      {n % 4 === 2 && <path d="M5 .6 9.8 9.4H.2Z" fill={c} />}
      {n % 4 === 3 && <rect x=".8" y=".8" width="8.4" height="8.4" fill={c} />}
    </svg>
  );
}
