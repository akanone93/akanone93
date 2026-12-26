// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
// biome-ignore-all lint/a11y/useSemanticElements: an ARIA table whose rows become cards on a phone
// biome-ignore-all lint/a11y/useFocusableInteractive: rows and cells of this table hold nothing to focus
import { Equal, EqualNot, Minus } from 'lucide-react';
import type { ReactNode } from 'react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';

export type Match = 'equal' | 'close' | 'differs' | 'missing';
export type MatchRow = { label: string; values: (ReactNode | undefined)[]; match: Match; why?: ReactNode };
const MATCH: Record<Match, { word: string; tone: string; icon: ReactNode }> = {
  equal: {
    word: en.evidence.match.equal,
    tone: 'text-mist-300',
    icon: <Equal size={14} className="text-emerald-400" />,
  },
  close: {
    word: en.evidence.match.close,
    tone: 'text-amber-200',
    icon: <span className="text-base leading-none text-amber-400">≈</span>,
  },
  differs: {
    word: en.evidence.match.differs,
    tone: 'text-rose-200',
    icon: <EqualNot size={14} className="text-rose-500" />,
  },
  missing: {
    word: en.evidence.match.missing,
    tone: 'text-mist-500',
    icon: <Minus size={14} className="text-mist-500" />,
  },
};

type Source = { name: string; note?: string };

function HeadRow({ sources, cols }: { sources: Source[]; cols: string }) {
  return (
    <div role="row" className="hidden bg-ink-750 md:grid" style={{ gridTemplateColumns: cols }}>
      <span role="columnheader" className="px-4 py-2.5 text-xs text-mist-400">
        {en.evidence.fact}
      </span>
      {sources.map((s) => (
        <span key={s.name} role="columnheader" className="px-4 py-2.5">
          <span className="block text-mist-100">{s.name}</span>
          {s.note && <span className="block text-[11px] text-mist-400">{s.note}</span>}
        </span>
      ))}
      <span role="columnheader" className="px-4 py-2.5 text-xs text-mist-400">
        {en.evidence.comparison}
      </span>
    </div>
  );
}

function FactRow({ row: r, sources, cols }: { row: MatchRow; sources: Source[]; cols: string }) {
  return (
    <div
      role="row"
      className={cx(
        'grid grid-cols-1 gap-y-1 border-t border-ink-750 px-4 py-3 first:border-t-0 md:items-start md:gap-y-0 md:px-0 md:py-0 md:[grid-template-columns:var(--cols)]',
        r.match === 'differs' && 'border-s-[3px] border-rose-500',
      )}
      style={{ ['--cols' as string]: cols }}
    >
      <span role="rowheader" className="text-xs text-mist-400 md:px-4 md:py-3">
        {r.label}
      </span>
      {sources.map((s, i) => (
        <span key={s.name} role="cell" className="flex gap-3 text-mist-100 md:block md:px-4 md:py-2.5">
          <span className="w-28 shrink-0 text-xs leading-5 text-mist-500 md:hidden">{s.name}</span>
          {r.values[i] ?? <span className="text-mist-500">{en.evidence.notGiven}</span>}
        </span>
      ))}
      <span role="cell" className={cx('flex items-start gap-2 text-xs md:px-4 md:py-3', MATCH[r.match].tone)}>
        <span aria-hidden className="flex h-4 w-4 shrink-0 items-center justify-center">
          {MATCH[r.match].icon}
        </span>
        <span>
          {MATCH[r.match].word}
          {r.why && <span className="block text-mist-400">{r.why}</span>}
        </span>
      </span>
    </div>
  );
}

/** The same facts from two or three sources, line by line, with a sign for each comparison and its reason. */
export function MatchTable({ sources, rows, caption }: { sources: Source[]; rows: MatchRow[]; caption: string }) {
  const cols = `minmax(96px,0.7fr) repeat(${sources.length}, minmax(0,1fr)) minmax(120px,0.8fr)`;
  return (
    <div role="table" aria-label={caption} className="bg-ink-850 text-sm">
      <HeadRow sources={sources} cols={cols} />
      {rows.map((r) => (
        <FactRow key={r.label} row={r} sources={sources} cols={cols} />
      ))}
    </div>
  );
}
