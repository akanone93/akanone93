// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The second person types the amount again. The page never learns the proposed amount. */
import { useRef, useState } from 'react';
import { en } from '../messages/en';
import { decimals } from '../money/format';
import { Button } from '../ui/primitives';

export type Compared = { equal: true } | { equal: false; left: number };

/** The minor units of a typed amount such as "12,000.00"; null if it is not exactly one. */
export function typedMinor(text: string, currency: string): bigint | null {
  const places = decimals(currency);
  const match = /^(\d{1,3}(?:,\d{3})*|\d+)(?:\.(\d+))?$/.exec(text.trim());
  if (places === null || !match) return null;
  const part = match[2] ?? '';
  if (part.length > places) return null;
  return BigInt(`${(match[1] ?? '').replaceAll(',', '')}${part.padEnd(places, '0')}`);
}

export function SecondEntry({
  currency,
  onCompare,
}: {
  currency: string;
  onCompare: (minor: bigint) => Promise<Compared>;
}) {
  const [text, setText] = useState('');
  const [says, setSays] = useState('');
  const [over, setOver] = useState(false);
  const busy = useRef(false);
  const compare = async () => {
    if (busy.current || over) return;
    const minor = typedMinor(text, currency);
    if (minor === null) {
      setSays(en.second.not);
      return;
    }
    busy.current = true;
    try {
      const found = await onCompare(minor);
      setOver(found.equal || found.left <= 0);
      setSays(found.equal ? en.second.equal : found.left > 0 ? en.second.notEqual(found.left) : en.second.used);
    } catch {
      setSays(en.second.unknown);
    } finally {
      busy.current = false;
    }
  };
  return (
    <form
      className="flex flex-wrap items-end gap-2"
      autoComplete="off"
      onSubmit={(e) => {
        e.preventDefault();
        compare();
      }}
    >
      <label className="flex flex-col gap-1 text-xs text-mist-400">
        {en.second.label} ({currency})
        <input
          inputMode="decimal"
          value={text}
          onChange={(e) => setText(e.target.value)}
          className="tnum min-h-10 bg-ink-750 px-3 text-sm text-mist-100"
        />
      </label>
      <Button variant="soft" type="submit" disabled={over}>
        {en.second.compare}
      </Button>
      <p role="status" className="basis-full text-sm text-mist-300">
        {says}
      </p>
    </form>
  );
}
