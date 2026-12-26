// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { en } from '../messages/en';

/** Steps of a journey: the filled part went on, the hatched part stopped there. */
export function Funnel({ steps, label }: { steps: { label: string; value: number; note?: string }[]; label: string }) {
  const first = Math.max(1, steps[0]?.value ?? 1);
  return (
    <ol aria-label={label} className="space-y-3">
      {steps.map((s, i) => {
        const before = steps[i - 1]?.value ?? s.value;
        const lost = before - s.value;
        return (
          <li key={s.label}>
            <div className="flex items-baseline gap-3 text-sm">
              <span className="min-w-0 flex-1 truncate text-mist-200">{s.label}</span>
              <span className="tnum text-mist-100">{s.value.toLocaleString('en-GB')}</span>
              <span className="tnum w-24 text-end text-xs text-mist-400">
                {i ? en.charts.stopped(lost) : en.charts.started}
              </span>
            </div>
            <div className="mt-1.5 flex h-3 gap-[2px]">
              <span className="bg-accent" style={{ width: `${(s.value / first) * 100}%` }} />
              {lost > 0 && <span className="hatch bg-ink-800" style={{ width: `${(lost / first) * 100}%` }} />}
            </div>
            {s.note && <div className="mt-1 text-[11px] text-mist-500">{s.note}</div>}
          </li>
        );
      })}
    </ol>
  );
}
