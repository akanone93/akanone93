// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { useEffect, useRef, useState } from 'react';
import type { Send } from '../act/once';
import { useOnce } from '../act/useOnce';
import { type Evidence, type KeyRequest, type Touch, touchKey } from './key';

export type Keys = Pick<KeyRequest, 'credentials' | 'domain' | 'patience'>;
export type Failure = Extract<Touch, { ok: false }>['why'];

/** One touch at a time, then one request that is repeated with the same key until it is answered. */
export function useSigning(statement: string, keys: Keys, send: Send<Evidence>, open: boolean) {
  const [progress, once] = useOnce(send);
  const [touching, setTouching] = useState(false);
  const [failure, setFailure] = useState<Failure | null>(null);
  const waiting = useRef<AbortController | null>(null);

  useEffect(() => {
    if (open) return;
    waiting.current?.abort();
    once.clear();
    setFailure(null);
  }, [open, once]);
  useEffect(() => () => waiting.current?.abort(), []);
  // A touch for content that is no longer shown is worth nothing.
  // biome-ignore lint/correctness/useExhaustiveDependencies: the statement is what ends the wait
  useEffect(() => () => waiting.current?.abort(), [statement]);

  const sign = async () => {
    if (waiting.current || once.open) return;
    const stop = new AbortController();
    waiting.current = stop;
    setTouching(true);
    setFailure(null);
    const touch = await touchKey({ ...keys, statement, signal: stop.signal });
    waiting.current = null;
    setTouching(false);
    if (stop.signal.aborted) return;
    if (touch.ok) await once.start(touch.evidence);
    else setFailure(touch.why);
  };
  return { progress, touching, failure, sign };
}
