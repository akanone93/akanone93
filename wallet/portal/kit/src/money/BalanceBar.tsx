// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import type { ReactNode } from 'react';
import { en } from '../messages/en';
import { Amount } from './Amount';
import { type Money, moneyText, share, units } from './format';
import { type Last, NotKnown } from './NotKnown';

export type BalanceProps = {
  available: Money | null;
  held: Money | null;
  /** Money that is expected, and money whose outcome is open: shown only when passed. */
  expected?: Money | null;
  open?: Money | null;
  last?: Last;
  holds?: ReactNode;
};

/** The balance as one bar: solid is available, hatched is not final, and every part is named. */
export function BalanceBar({ available, held, expected, open, last, holds }: BalanceProps) {
  const t = en.signs;
  const rest = [
    { word: t.held, money: held },
    ...(expected === undefined ? [] : [{ word: t.expected, money: expected }]),
    ...(open === undefined ? [] : [{ word: t.openOutcome, money: open }]),
  ];
  const all = [{ word: t.available, money: available }, ...rest];
  const values = all.map((x) => (x.money && moneyText(x.money) !== null ? units(x.money.minor) : null));
  const sameCurrency = all.every((x) => x.money?.currency === available?.currency);
  const known = sameCurrency && values.every((v) => v !== null && v >= 0n);
  const total = known ? values.reduce<bigint>((a, v) => a + (v ?? 0n), 0n) : 0n;
  return (
    <div>
      <div className="flex flex-wrap items-end justify-between gap-x-8 gap-y-3">
        <div>
          <div className="text-sm text-mist-300">{t.available}</div>
          <Amount money={available} last={last} size="tile" className="mt-1" />
        </div>
        <div className="flex flex-wrap gap-x-8 gap-y-3 text-end">
          {rest.map((x) => (
            <div key={x.word}>
              <div className="flex items-center justify-end gap-1.5 text-sm text-mist-300">
                <span aria-hidden className="hatch size-2.5 bg-ink-750" />
                {x.word}
              </div>
              <Amount money={x.money} className="mt-1 text-base" />
            </div>
          ))}
        </div>
      </div>
      {known ? (
        <div
          className="mt-4 flex h-3 gap-[2px] bg-ink-750"
          role="img"
          aria-label={t.balance(all.map((x) => `${x.word} ${moneyText(x.money)}`).join(', '))}
        >
          {all.map((x, i) =>
            (values[i] ?? 0n) > 0n ? (
              <span
                key={x.word}
                data-part={i === 0 ? 'solid' : 'hatched'}
                className={i === 0 ? 'bg-accent' : 'hatch min-w-1 bg-ink-750 last:rounded-r-[4px]'}
                style={{ width: `${share(values[i] ?? 0n, total)}%` }}
              />
            ) : null,
          )}
        </div>
      ) : (
        <div className="mt-4 text-xs">
          <NotKnown last={last} />
        </div>
      )}
      {holds && <div className="mt-3 text-xs leading-[18px] text-mist-400">{holds}</div>}
    </div>
  );
}
