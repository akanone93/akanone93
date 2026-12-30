// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Check as CheckIcon, CornerUpLeft, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { cx } from '../ui/primitives';

export type Leg = { state: 'done' | 'running' | 'waiting' | 'failed' | 'returned'; label: string; time?: string };

function useComet(state: Leg['state']) {
  // A light travels the leg once, at the moment it is done. Nothing moves when the page opens.
  const [run, setRun] = useState(false);
  const was = useRef(state);
  useEffect(() => {
    if (state === 'done' && was.current !== 'done') {
      setRun(true);
      const t = setTimeout(() => setRun(false), 800);
      was.current = state;
      return () => clearTimeout(t);
    }
    was.current = state;
  }, [state]);
  return run;
}

export function LegLine({ leg }: { leg: Leg }) {
  const run = useComet(leg.state);
  const sign = {
    done: <CheckIcon size={12} className="text-emerald-400" />,
    running: null,
    waiting: null,
    failed: <X size={12} className="text-rose-500" />,
    returned: <CornerUpLeft size={12} className="text-amber-400" />,
  }[leg.state];
  return (
    <li className="relative flex min-h-12 items-center gap-3 ps-[19px] md:min-h-0 md:min-w-[72px] md:flex-1 md:flex-col md:items-stretch md:gap-0 md:ps-0 md:pt-[19px]">
      <span
        aria-hidden
        className={cx(
          'absolute inset-y-0 start-[19px] w-[2px] md:relative md:inset-auto md:block md:h-[2px] md:w-full',
          leg.state === 'done' && 'bg-mist-500',
          leg.state === 'returned' && 'bg-amber-400/70',
          leg.state === 'waiting' && 'border-s border-dashed border-ink-500 md:border-s-0 md:border-t',
          leg.state === 'failed' && 'bg-[linear-gradient(90deg,#fa4d56_0_38%,transparent_38%_62%,#525252_62%)]',
          leg.state === 'running' && 'leg-flow max-md:bg-accent max-md:[background-image:none]',
        )}
      >
        {run && (
          <span className="comet max-md:hidden">
            <span className="flare" style={{ left: 0, top: 0, ['--flare-size' as string]: 0.4 }} />
          </span>
        )}
      </span>
      <span className="ps-5 md:px-2 md:pt-2 md:text-center">
        <span className="flex items-center gap-1 text-xs text-mist-300 md:justify-center">
          {sign}
          {leg.label}
        </span>
        {leg.time && <span className="tnum block text-[11px] text-mist-500">{leg.time}</span>}
      </span>
    </li>
  );
}
