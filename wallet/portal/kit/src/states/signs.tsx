// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { ArrowDownLeft, ArrowUpRight } from 'lucide-react';
import { en } from '../messages/en';

export type Actor = 'customer' | 'staff' | 'software' | 'look';

const SHAPE: Record<Actor, string> = {
  customer: 'size-2.5 rounded-full bg-mist-300',
  staff: 'size-2.5 bg-mist-300',
  software: 'size-2.5 border border-mist-300',
  look: 'size-2 rotate-45 bg-amber-400',
};

/** Who acted, as a shape with its word. The word is always there; hidden only from the eye on request. */
export function ActorSign({ actor, hideWord }: { actor: Actor; hideWord?: boolean }) {
  return (
    <span className="inline-flex items-center gap-2 text-xs text-mist-300">
      <span aria-hidden data-shape={actor} className={`inline-block shrink-0 ${SHAPE[actor]}`} />
      <span className={hideWord ? 'sr-only' : undefined}>{en.signs[actor]}</span>
    </span>
  );
}

/** Money in is filled, money out is outlined. Neither is good or bad, so neither is green or red. */
export function DirectionSign({
  direction,
  word,
  hideWord,
}: {
  direction: 'in' | 'out';
  word?: string;
  hideWord?: boolean;
}) {
  const text = word ?? (direction === 'in' ? en.signs.moneyIn : en.signs.moneyOut);
  const Arrow = direction === 'in' ? ArrowDownLeft : ArrowUpRight;
  return (
    <span className="inline-flex items-center gap-1.5 text-mist-300">
      <span
        aria-hidden
        data-direction={direction}
        className={`inline-flex size-4 items-center justify-center ${direction === 'in' ? 'bg-mist-300 text-ink-900' : 'shadow-[inset_0_0_0_1px_#ffffff]'}`}
      >
        <Arrow size={12} />
      </span>
      <span className={hideWord ? 'sr-only' : 'text-xs'}>{text}</span>
    </span>
  );
}
