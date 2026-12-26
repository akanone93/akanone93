// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Asks the server which version of the portal it offers (PRT-015). */
import { useEffect, useState } from 'react';
import { versionState } from './action';
import { VERSION } from './release';

export const ASK_EVERY = 30_000;

export function useVersion() {
  const [state, setState] = useState<{ offered: string; since: number } | null>(null);
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const ask = async () => {
      setNow(Date.now());
      const found: unknown = await fetch('/version.json', { cache: 'no-store' })
        .then((r) => r.json())
        .catch(() => null);
      const offered = (found as { version?: unknown } | null)?.version;
      if (typeof offered !== 'string' || offered === VERSION) return;
      setState((before) => before ?? { offered, since: Date.now() });
    };
    ask();
    const tick = setInterval(ask, ASK_EVERY);
    return () => clearInterval(tick);
  }, []);
  return versionState(VERSION, state?.offered ?? null, state?.since ?? null, now);
}
