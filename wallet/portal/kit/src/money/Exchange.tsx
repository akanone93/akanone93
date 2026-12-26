// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { en } from '../messages/en';
import { Amount } from './Amount';
import type { Money } from './format';

export type ExchangeProps = { from: Money | null; to: Money | null; rate: string; margin?: string; validFor?: string };

/** What leaves and what arrives, with the rate as the quote wrote it; nothing is computed here. */
export function Exchange({ from, to, rate, margin, validFor }: ExchangeProps) {
  const t = en.signs;
  return (
    <div className="grid grid-cols-1 gap-px bg-ink-750 sm:grid-cols-2">
      {[
        { word: t.sent, money: from },
        { word: t.received, money: to },
      ].map((x) => (
        <div key={x.word} className="bg-ink-850 p-4">
          <div className="text-sm text-mist-300">{x.word}</div>
          <Amount money={x.money} size="tile" className="mt-2" />
        </div>
      ))}
      <div className="tnum bg-ink-850 px-4 py-2.5 text-xs text-mist-400 sm:col-span-2">
        <bdi dir="ltr">{rate}</bdi>
        {[margin && t.margin(margin), validFor && t.rateHeld(validFor)].map((x) => x && ` · ${x}`)}
      </div>
    </div>
  );
}
