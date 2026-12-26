// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { Once, type Pace, type Progress, type Send } from './once';

/** One request of a part, with its progress. A returning connection repeats an open one at once. */
export function useOnce<T>(send: Send<T>, pace?: Pace): [Progress, Once<T>] {
  const latest = useRef(send);
  latest.current = send;
  const [once] = useState(() => new Once<T>(() => latest.current, pace));
  useEffect(() => {
    window.addEventListener('online', once.hurry);
    return () => window.removeEventListener('online', once.hurry);
  }, [once]);
  return [useSyncExternalStore(once.subscribe, once.now), once];
}
