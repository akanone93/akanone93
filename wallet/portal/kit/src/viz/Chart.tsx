// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Bars on one axis, with a sentence, a table of the same values and a shape besides each colour. */
import { en } from '../messages/en';
import { moneyText } from '../money/format';
import { SERIES } from '../ui/primitives';

export type Series = { key: string; label: string; values: readonly (bigint | null)[] };

const SHAPES = ['●', '■', '▲', '◆'];

/** The height of a bar in thousandths of the largest value. */
export function share(value: bigint, largest: bigint): number {
  return largest > 0n && value > 0n ? Number((value * 1000n) / largest) / 10 : 0;
}

export function Chart({ says, currency, points, series }: ChartProps) {
  const all = series.flatMap((s) => s.values).filter((v): v is bigint => v !== null);
  // biome-ignore lint/complexity/useMathMinMax: Math.max takes no bigint
  const largest = all.reduce((a, b) => (b > a ? b : a), 0n);
  const text = (v: bigint | null | undefined) =>
    v === null || v === undefined ? en.signs.notKnown : (moneyText({ minor: v, currency }) ?? en.signs.notKnown);
  return (
    <figure className="bg-ink-850 p-4">
      <figcaption className="text-sm text-mist-100">{says}</figcaption>
      <div role="img" aria-label={says} className="ltr mt-3 flex h-40 items-end gap-3 border-b border-ink-600">
        {points.map((point, at) => (
          <div key={point} className="flex h-full min-w-0 flex-1 items-end gap-[2px]">
            {series.slice(0, 4).map((s, i) => (
              <div key={s.key} className="flex h-full flex-1 flex-col justify-end text-center">
                <span aria-hidden data-part="shape" className="text-[10px]" style={{ color: SERIES[i] }}>
                  {s.values[at] === null ? '?' : SHAPES[i]}
                </span>
                <span style={{ height: `${share(s.values[at] ?? 0n, largest) * 0.85}%`, background: SERIES[i] }} />
              </div>
            ))}
          </div>
        ))}
      </div>
      <ul className="mt-2 flex flex-wrap gap-4 text-xs text-mist-300">
        {series.slice(0, 4).map((s, i) => (
          <li key={s.key}>
            <span aria-hidden style={{ color: SERIES[i] }}>
              {SHAPES[i]}{' '}
            </span>
            {s.label}
          </li>
        ))}
      </ul>
      <div className="sr-only">
        <table>
          <caption>{says}</caption>
          <tbody>
            {series.slice(0, 4).map((s) => (
              <tr key={s.key}>
                <th scope="row">{s.label}</th>
                {points.map((point, at) => (
                  <td key={point}>
                    {point}: {text(s.values[at])}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </figure>
  );
}

export type ChartProps = { says: string; currency: string; points: readonly string[]; series: readonly Series[] };
