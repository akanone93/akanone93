// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
// biome-ignore-all lint/suspicious/noArrayIndexKey: four fixed marks
import { en } from '../messages/en';
import { cx } from '../ui/primitives';

export type Level = 'normal' | 'tightened' | 'safe' | 'read_only' | 'closed';
export const LEVELS: readonly Level[] = ['normal', 'tightened', 'safe', 'read_only', 'closed'];

function Step({ level, at, open }: { level: Level; at: boolean; open: number }) {
  return (
    <>
      <span className="flex h-2 gap-[2px]" aria-hidden>
        {Array.from({ length: 4 }, (_, k) => (
          <span
            key={k}
            className={cx('flex-1', k < open ? (at ? 'bg-accent-strong' : 'bg-mist-500') : 'hatch')}
            style={{ ['--hatch' as string]: at ? '#6f6f6f' : '#525252' }}
          />
        ))}
      </span>
      <span className={cx('mt-3 block text-sm', at ? 'font-medium text-ink-900' : 'text-mist-200')}>
        {en.level.name[level]}
      </span>
      <span className={cx('block text-xs', at ? 'text-ink-700' : 'text-mist-400')}>{en.level.line[level]}</span>
    </>
  );
}

/** The five levels side by side; the present one is inverse. The further right, the less is open. */
export function LevelScale({ value, onPick }: { value: Level; onPick?: (l: Level) => void }) {
  const at = LEVELS.indexOf(value);
  return (
    <ol className="grid grid-cols-1 gap-px bg-ink-750 sm:grid-cols-5" aria-label={en.level.scale(en.level.name[value])}>
      {LEVELS.map((l, i) => {
        const inner = <Step level={l} at={i === at} open={4 - i} />;
        const look = cx('block h-full w-full p-4 text-start', i === at ? 'bg-mist-100' : 'bg-ink-850');
        return (
          <li key={l} aria-current={i === at ? 'step' : undefined}>
            {onPick && i !== at ? (
              <button
                type="button"
                onClick={() => onPick(l)}
                className={cx(
                  look,
                  'cursor-pointer outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white',
                )}
              >
                {inner}
              </button>
            ) : (
              <span className={look}>{inner}</span>
            )}
          </li>
        );
      })}
    </ol>
  );
}
