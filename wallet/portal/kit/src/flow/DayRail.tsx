// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { useEffect, useRef } from 'react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';

const pct = (h: number) => `${(h / 24) * 100}%`;

export type DayMark = { at: number; label: string; time: string; state: 'done' | 'next' | 'later' | 'missed' };

function Mark({ mark: m }: { mark: DayMark }) {
  return (
    <span className="absolute top-1/2" style={{ insetInlineStart: pct(m.at) }}>
      <span
        className={cx(
          'absolute -start-[4.5px] -top-[4.5px] size-[9px]',
          m.state === 'done' && 'bg-mist-300',
          m.state === 'next' && 'bg-ink-850 border-2 border-accent',
          m.state === 'later' && 'border border-ink-500 bg-ink-850',
          m.state === 'missed' && 'rotate-45 bg-rose-500',
        )}
      />
      <span className="absolute bottom-3 w-28 -translate-x-1/2 text-center rtl:translate-x-1/2">
        <span
          className={cx(
            'block truncate text-xs',
            m.state === 'missed' ? 'text-rose-200' : m.state === 'later' ? 'text-mist-500' : 'text-mist-200',
          )}
        >
          {m.label}
        </span>
        <span className="tnum block text-[10px] text-mist-500">{m.time}</span>
      </span>
    </span>
  );
}

function Hours({ now }: { now: number }) {
  return Array.from({ length: 9 }, (_, i) => i)
    .filter((i) => Math.abs(i * 3 - now) > 1)
    .map((i) => (
      <span
        key={i}
        className="tnum absolute top-3 -translate-x-1/2 text-[10px] text-mist-500 rtl:translate-x-1/2"
        style={{ insetInlineStart: pct(i * 3) }}
      >
        {String(i * 3).padStart(2, '0')}
      </span>
    ));
}

/** One business day from opening to closing: what has run, what is next, where the day stands now. */
export function DayRail({
  marks,
  now,
  nowLabel,
  windows = [],
  label,
}: {
  marks: DayMark[];
  now: number;
  nowLabel: string;
  windows?: { from: number; to: number; label: string }[];
  label: string;
}) {
  // Where the rail is wider than the screen, it opens at the present.
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const b = box.current;
    if (b && b.scrollWidth > b.clientWidth + 48) b.scrollLeft = (now / 24) * b.scrollWidth - b.clientWidth / 2;
  }, [now]);
  return (
    // biome-ignore lint/a11y/useSemanticElements: not a group of form fields
    <div
      ref={box}
      // biome-ignore lint/a11y/noNoninteractiveTabindex: a region that scrolls must be reached by keyboard
      tabIndex={0}
      role="group"
      aria-label={label}
      className="no-bar overflow-x-auto bg-ink-850 outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white"
    >
      <div
        role="img"
        aria-label={en.flow.day(
          label,
          marks.map((m) => `${m.time} ${m.label}, ${en.flow.mark[m.state]}`).join('; '),
          nowLabel,
        )}
        className="relative h-[96px] min-w-[720px] px-4"
      >
        <div className="absolute inset-x-12 top-[46px] h-[2px] bg-ink-600">
          <span className="absolute inset-y-0 start-0 bg-mist-500" style={{ width: pct(now) }} />
          {windows.map((w) => (
            <span
              key={w.label}
              title={w.label}
              className="hatch absolute -top-[5px] h-3 bg-ink-750"
              style={{ insetInlineStart: pct(w.from), width: pct(w.to - w.from) }}
            />
          ))}
          <Hours now={now} />
          {marks.map((m) => (
            <Mark key={m.time + m.label} mark={m} />
          ))}
          <span className="absolute -top-2 h-[18px] w-px bg-accent" style={{ insetInlineStart: pct(now) }}>
            <span className="tnum absolute top-[26px] -translate-x-1/2 whitespace-nowrap bg-accent-strong px-1.5 text-[10px] leading-4 text-white rtl:translate-x-1/2">
              {nowLabel}
            </span>
          </span>
        </div>
      </div>
    </div>
  );
}
