// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { useEffect, useState } from 'react';
import { type Signable, signable } from './rows';

type Read = { of: string; signed: Signable | null };

/** The signable content; undefined while it is read, null if it cannot be signed. */
export function useRead(statement: string, content: string): Signable | null | undefined {
  const [found, setFound] = useState<Read | null>(null);
  const of = JSON.stringify([statement, content]);
  useEffect(() => {
    let current = true;
    signable(statement, content).then((signed) => current && setFound({ of, signed }));
    return () => {
      current = false;
    };
  }, [of, statement, content]);
  return found?.of === of ? found.signed : undefined;
}
