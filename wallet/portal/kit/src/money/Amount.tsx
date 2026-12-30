// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { en } from '../messages/en';
import { DirectionSign } from '../states/signs';
import { cx } from '../ui/primitives';
import { type Money, moneyText, parts } from './format';
import { type Last, NotKnown } from './NotKnown';

const SIZES = {
  row: ['text-sm', 'text-xs'],
  tile: ['text-[28px] font-light leading-9 sm:text-[32px] sm:leading-10', 'text-lg'],
  hero: ['text-[34px] font-light leading-[42px] sm:text-[54px] sm:leading-[64px]', 'text-xl sm:text-[28px]'],
} as const;

export type AmountProps = {
  money: Money | null | undefined;
  size?: keyof typeof SIZES;
  direction?: 'in' | 'out';
  last?: Last;
  strike?: boolean;
  className?: string;
};

/** One amount with all decimals of its currency; what is not an amount is shown as not known. */
export function Amount({ money, size = 'row', direction, last, strike, className }: AmountProps) {
  const p = parts(money);
  if (!p) return <NotKnown last={last} className={className} />;
  const [main, small] = SIZES[size];
  return (
    <span
      className={cx(
        'tnum ltr inline-flex items-baseline gap-[0.35em] whitespace-nowrap text-mist-100',
        main,
        strike && 'line-through decoration-1 opacity-60',
        className,
      )}
    >
      {direction && (
        <span className="self-center">
          <DirectionSign
            direction={direction}
            word={direction === 'in' ? en.signs.moneyIn : en.signs.moneyOut}
            hideWord
          />
        </span>
      )}
      <span aria-hidden className={cx('text-mist-400', small)}>
        {p.currency}
      </span>
      <span aria-hidden>
        {p.sign}
        {p.whole}
        {p.part && <span className={size === 'row' ? 'text-mist-300' : cx('text-mist-400', small)}>.{p.part}</span>}
      </span>
      <span className="sr-only">{moneyText(money)}</span>
    </span>
  );
}
