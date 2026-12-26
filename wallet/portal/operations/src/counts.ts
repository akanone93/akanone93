// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The counts of the five entries, read anew so that none is older than 15 s (PRT-061). */
import { useEffect, useState } from 'react';
import { opens } from './engine';
import { countOf } from './guard';
import { countRead, countRequest } from './lists';
import type { Signed } from './session';

export const EVERY = 10_000;

export function useCounts(signed: Signed | null, labels: readonly string[]) {
  const [counts, setCounts] = useState<Record<string, { value: number; at: number }>>({});
  const [now, setNow] = useState(Date.now());
  const wanted = labels.join();
  useEffect(() => {
    if (!signed) return setCounts({});
    const read = async () => {
      setNow(Date.now());
      for (const label of wanted.split(',')) {
        const found = countRequest(label);
        if (!found || !opens(found.op, signed.rights)) continue;
        const answer = await signed.client.call(found.op, found.request);
        const value = answer.kind === 'ok' ? countRead(answer.value) : null;
        if (value !== null) setCounts((all) => ({ ...all, [label]: { value, at: Date.now() } }));
      }
    };
    read();
    const tick = setInterval(read, EVERY);
    return () => clearInterval(tick);
  }, [signed, wanted]);
  return (label: string) => countOf(label, counts[label], now);
}
