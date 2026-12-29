// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Holds the data of a case only while the session lives. After its end nothing of it stays in the page. */
import { type ReactNode, useEffect, useState } from 'react';
import { en } from '../messages/en';

const CHANNEL = 'wallet-session';

/**
 * `ended` comes from the application; `until` is the time at which a view expires. The end of one tab
 * ends the others. The children are removed, not hidden, so their state leaves memory with them.
 */
export function Session({ ended, until, children }: { ended: boolean; until?: number; children: () => ReactNode }) {
  const [gone, setGone] = useState(false);
  useEffect(() => {
    const channel = new BroadcastChannel(CHANNEL);
    channel.onmessage = () => setGone(true);
    if (ended) channel.postMessage('ended');
    return () => channel.close();
  }, [ended]);
  useEffect(() => {
    if (ended) setGone(true);
    if (until === undefined) return;
    const check = () => Date.now() >= until && setGone(true);
    const timer = setInterval(check, 250);
    document.addEventListener('visibilitychange', check);
    check();
    return () => {
      clearInterval(timer);
      document.removeEventListener('visibilitychange', check);
    };
  }, [ended, until]);
  if (!gone && !ended) return children();
  return (
    <div role="alert" data-part="ended" className="bg-ink-850 p-6">
      <p className="text-base text-mist-100">{en.session.ended}</p>
      <p className="text-sm text-mist-400">{en.session.again}</p>
    </div>
  );
}
