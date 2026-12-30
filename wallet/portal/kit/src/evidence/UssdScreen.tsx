// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
// biome-ignore-all lint/suspicious/noArrayIndexKey: lines of one screen text never move
import { en } from '../messages/en';
import { cx } from '../ui/primitives';

function Lines({ text, onKey }: { text: string; onKey?: (k: string) => void }) {
  return text.split('\n').map((l, i) => {
    const m = /^(\d{1,2}|[0#*])[.)]?\s/.exec(l);
    return m && onKey ? (
      <button
        key={`${i}:${l}`}
        type="button"
        onClick={() => onKey(m[1])}
        className="block w-full cursor-pointer text-start outline-none hover:bg-ink-750 focus-visible:outline-2 focus-visible:outline-white"
      >
        {l}
      </button>
    ) : (
      <span key={`${i}:${l}`} className="block min-h-6 whitespace-pre-wrap break-words">
        {l}
      </span>
    );
  });
}

/** One screen of the USSD menu as a simple phone shows it, with the length that the network allows. */
export function UssdScreen({
  text,
  limit,
  page,
  onKey,
}: {
  text: string;
  limit: number;
  page?: string;
  onKey?: (k: string) => void;
}) {
  const used = [...text].length;
  const over = used > limit;
  return (
    <div className="w-full max-w-[280px]">
      <div className="bg-ink-950 p-4 font-mono text-[13px] leading-6 text-mist-100 outline outline-1 outline-ink-600">
        <Lines text={text} onKey={onKey} />
        <span aria-hidden className="mt-2 block border-b border-mist-400 pb-0.5 text-mist-400">
          _
        </span>
      </div>
      <div className="mt-2 flex items-center justify-between text-xs">
        <span className="text-mist-500">{page}</span>
        <span className={cx('tnum', over ? 'text-rose-300' : 'text-mist-400')}>
          {over ? en.evidence.tooLong(used - limit) : en.evidence.used(used, limit)}
        </span>
      </div>
      <div className="mt-1 h-[3px] bg-ink-750">
        <span
          className={cx('block h-full', over ? 'bg-rose-500' : 'bg-accent')}
          style={{ width: `${Math.min(100, (used / limit) * 100)}%` }}
        />
      </div>
    </div>
  );
}
